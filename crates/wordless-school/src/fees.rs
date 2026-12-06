//! Fees (P3 Edu): schedules, payments, server-side verification,
//! receipts and the debtors list. All money is integer kobo
//! (naira, 01-design-tokens §7); formatting happens at render.
//!
//! Verification rule (the whole point of this module): a payment
//! is marked `verified` ONLY by a server-side check, never by
//! anything the browser claims.
//!
//! * `mock` — the test provider. Verification checks the server's
//!   own ledger: the payment row exists, is still `pending`, and
//!   its amount equals the fee schedule's amount. The browser
//!   supplies only the payment id; the amounts come from the
//!   database. There is no browser-supplied amount anywhere in
//!   this flow.
//! * `paystack` / `flutterwave` — verification happens through
//!   the provider WEBHOOK, reusing the existing signature checks
//!   in `wordless-commerce` (`verify_paystack_webhook`:
//!   HMAC-SHA512; `verify_flutterwave_webhook`: `verif-hash`).
//!   The webhook handler then checks the amount in the payload
//!   against the ledger (Paystack sends kobo, Flutterwave sends
//!   major units — naira — so the Flutterwave amount is × 100
//!   before comparing) and the currency is NGN. The
//!   `POST .../verify` endpoint for these providers answers 409
//!   `verify_via_webhook`: the browser cannot verify a real
//!   provider payment, only the provider's signed callback can.
//!   (The kernel `HttpClient` offers POST only, so there is no
//!   server-side GET `transaction/verify` to reuse — the webhook
//!   is the existing verification path, same as the shop.)
//!
//! Receipts: `WL-RCT-` + 8 hex chars from the reference; the
//! receipt is the verified payment row, rendered as print HTML
//! by the worker (same pattern as certificates — no PDF library
//! in the Worker).

use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};
use wordless_commerce::payments::{verify_webhook, PaymentSecrets};
use wordless_db::row::{row_int, row_opt_text, row_text};
use wordless_db::{exec_run, Db, Param};
use wordless_kernel::error::{bad_request, conflict, not_found, WordlessError};
use wordless_kernel::time::{now_iso, now_ms};

use crate::admissions::get_student;
use crate::types::{DebtorRow, FeeBalance, FeePayment, FeeSchedule};

fn sha_hex(input: &str, take: usize) -> String {
    let hash = Sha256::digest(input.as_bytes());
    hash.iter()
        .take(take)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Process-wide sequence mixed into every minted payment reference.
///
/// The reference used to be a hash of (student, schedule, wall-clock ms)
/// only, so two payments created in the same millisecond for the same
/// student and schedule minted the *identical* reference and the second
/// INSERT hit the UNIQUE constraint (409 `reference_taken`). That is a
/// real production race, not just a test flake — and it gets more likely
/// on faster machines. The counter makes two mints in one process never
/// share an input; the retry in `create_fee_payment` covers the residual
/// cross-process case.
static PAYMENT_SEQ: AtomicU64 = AtomicU64::new(0);

fn mint_fee_reference(student_id: i64, fee_schedule_id: i64) -> String {
    let seq = PAYMENT_SEQ.fetch_add(1, Ordering::Relaxed);
    format!(
        "WLF-{}",
        sha_hex(
            &format!(
                "wl-fee|{student_id}|{fee_schedule_id}|{}|{}|{seq}",
                now_ms(),
                now_iso()
            ),
            6
        )
    )
}

fn row_to_schedule(row: &wordless_db::Row) -> FeeSchedule {
    FeeSchedule {
        id: row_int(row, "id"),
        name: row_text(row, "name"),
        class_arm_id: row.get("class_arm_id").and_then(|v| v.as_i64()),
        class_arm_name: row_text(row, "class_arm_name"),
        amount_kobo: row_int(row, "amount_kobo"),
        session: row_text(row, "session"),
        term: row_text(row, "term"),
        due_date: row_opt_text(row, "due_date"),
        created_at: row_text(row, "created_at"),
    }
}

fn row_to_payment(row: &wordless_db::Row) -> FeePayment {
    FeePayment {
        id: row_int(row, "id"),
        student_id: row_int(row, "student_id"),
        student_name: row_text(row, "student_name"),
        fee_schedule_id: row_int(row, "fee_schedule_id"),
        fee_name: row_text(row, "fee_name"),
        reference: row_text(row, "reference"),
        provider: row_text(row, "provider"),
        amount_kobo: row_int(row, "amount_kobo"),
        status: row_text(row, "status"),
        receipt_no: row_opt_text(row, "receipt_no"),
        verified_at: row_opt_text(row, "verified_at"),
        created_at: row_text(row, "created_at"),
    }
}

fn payment_select() -> &'static str {
    "SELECT p.*, COALESCE(s.first_name || ' ' || s.last_name, '') AS student_name, \
     COALESCE(f.name, '') AS fee_name FROM wl_edu_fee_payments p \
     LEFT JOIN wl_edu_students s ON s.id = p.student_id \
     LEFT JOIN wl_edu_fee_schedules f ON f.id = p.fee_schedule_id"
}

// ---------------------------------------------------------------- schedules

pub async fn create_fee_schedule(
    db: &dyn Db,
    site_id: i64,
    name: &str,
    class_arm_id: Option<i64>,
    amount_kobo: i64,
    session: &str,
    term: &str,
    due_date: Option<&str>,
) -> Result<FeeSchedule, WordlessError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(bad_request("Fee name is required."));
    }
    if amount_kobo < 0 {
        return Err(bad_request("Fee amount cannot be negative."));
    }
    if let Some(arm) = class_arm_id {
        if crate::admissions::get_class_arm(db, arm).await?.is_none() {
            return Err(not_found("Class arm not found."));
        }
    }
    let now = now_iso();
    let meta = exec_run(
        db,
        "INSERT INTO wl_edu_fee_schedules (site_id, name, class_arm_id, amount_kobo, session, term, due_date, created_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        &[
            Param::Integer(site_id),
            Param::Text(name.to_string()),
            class_arm_id.map_or(Param::Null, Param::Integer),
            Param::Integer(amount_kobo),
            Param::Text(session.trim().to_string()),
            Param::Text(term.trim().to_string()),
            due_date.map_or(Param::Null, |d| Param::Text(d.to_string())),
            Param::Text(now),
        ],
    )
    .await?;
    let id = meta.last_row_id.unwrap_or(0);
    get_fee_schedule(db, id).await?.ok_or_else(|| not_found("Fee schedule not found."))
}

pub async fn get_fee_schedule(db: &dyn Db, id: i64) -> Result<Option<FeeSchedule>, WordlessError> {
    let row = db
        .query_one(
            "SELECT f.*, COALESCE(a.name, '') AS class_arm_name FROM wl_edu_fee_schedules f \
             LEFT JOIN wl_edu_class_arms a ON a.id = f.class_arm_id WHERE f.id = ? LIMIT 1",
            &[Param::Integer(id)],
        )
        .await?;
    Ok(row.as_ref().map(row_to_schedule))
}

pub async fn list_fee_schedules(
    db: &dyn Db,
    site_id: i64,
    session: &str,
) -> Result<Vec<FeeSchedule>, WordlessError> {
    let (sql, params): (String, Vec<Param>) = if session.is_empty() {
        (
            "SELECT f.*, COALESCE(a.name, '') AS class_arm_name FROM wl_edu_fee_schedules f \
             LEFT JOIN wl_edu_class_arms a ON a.id = f.class_arm_id WHERE f.site_id = ? ORDER BY f.session DESC, f.name ASC".to_string(),
            vec![Param::Integer(site_id)],
        )
    } else {
        (
            "SELECT f.*, COALESCE(a.name, '') AS class_arm_name FROM wl_edu_fee_schedules f \
             LEFT JOIN wl_edu_class_arms a ON a.id = f.class_arm_id WHERE f.site_id = ? AND f.session = ? ORDER BY f.name ASC".to_string(),
            vec![Param::Integer(site_id), Param::Text(session.to_string())],
        )
    };
    let rows = db.query_all(&sql, &params).await?;
    Ok(rows.iter().map(row_to_schedule).collect())
}

// ---------------------------------------------------------------- balances

/// A student's balance per applicable schedule: schedules for
/// their class arm, plus school-wide ones (class_arm_id NULL).
/// Only `verified` payments count as paid.
pub async fn student_fee_balance(
    db: &dyn Db,
    student_id: i64,
    session: &str,
) -> Result<Vec<FeeBalance>, WordlessError> {
    let student = get_student(db, student_id)
        .await?
        .ok_or_else(|| not_found("Student not found."))?;
    let schedules = db
        .query_all(
            "SELECT * FROM wl_edu_fee_schedules WHERE session = ? AND (class_arm_id IS NULL OR class_arm_id = ?) ORDER BY name ASC",
            &[
                Param::Text(session.to_string()),
                student.class_arm_id.map_or(Param::Null, Param::Integer),
            ],
        )
        .await?;
    let mut out = Vec::new();
    for s in &schedules {
        let schedule_id = row_int(s, "id");
        let paid_row = db
            .query_one(
                "SELECT COALESCE(SUM(amount_kobo), 0) AS paid FROM wl_edu_fee_payments \
                 WHERE student_id = ? AND fee_schedule_id = ? AND status = 'verified'",
                &[Param::Integer(student_id), Param::Integer(schedule_id)],
            )
            .await?;
        let paid = paid_row.map(|r| row_int(&r, "paid")).unwrap_or(0);
        let amount = row_int(s, "amount_kobo");
        out.push(FeeBalance {
            fee_schedule_id: schedule_id,
            fee_name: row_text(s, "name"),
            amount_kobo: amount,
            paid_kobo: paid,
            outstanding_kobo: (amount - paid).max(0),
        });
    }
    Ok(out)
}

/// The debtors list for a session (and optional term): every active
/// student who still owes on at least one schedule.
pub async fn debtors_list(
    db: &dyn Db,
    site_id: i64,
    session: &str,
    term: &str,
) -> Result<Vec<DebtorRow>, WordlessError> {
    let students = crate::admissions::list_students(db, site_id, None, "active").await?;
    let mut out = Vec::new();
    for student in students {
        if !session.is_empty() && student.session != session {
            continue;
        }
        let owed = if term.is_empty() {
            student_fee_balance(db, student.id, &student.session)
                .await?
                .iter()
                .map(|b| b.outstanding_kobo)
                .sum()
        } else {
            term_outstanding(db, student.id, student.class_arm_id, &student.session, term).await?
        };
        if owed > 0 {
            out.push(DebtorRow {
                student_id: student.id,
                student_name: format!("{} {}", student.first_name, student.last_name),
                admission_number: student.admission_number.clone(),
                class_arm_name: student.class_arm_name.clone(),
                outstanding_kobo: owed,
            });
        }
    }
    out.sort_by(|a, b| b.outstanding_kobo.cmp(&a.outstanding_kobo));
    Ok(out)
}

async fn term_outstanding(
    db: &dyn Db,
    student_id: i64,
    class_arm_id: Option<i64>,
    session: &str,
    term: &str,
) -> Result<i64, WordlessError> {
    let schedules = db
        .query_all(
            "SELECT f.id AS id, f.amount_kobo AS amount_kobo, \
             COALESCE((SELECT SUM(p.amount_kobo) FROM wl_edu_fee_payments p WHERE p.student_id = ? AND p.fee_schedule_id = f.id AND p.status = 'verified'), 0) AS paid \
             FROM wl_edu_fee_schedules f WHERE f.session = ? AND f.term = ? AND (f.class_arm_id IS NULL OR f.class_arm_id = ?)",
            &[Param::Integer(student_id), Param::Text(session.to_string()), Param::Text(term.to_string()), class_arm_id.map_or(Param::Null, Param::Integer)],
        )
        .await?;
    Ok(schedules
        .iter()
        .map(|s| (row_int(s, "amount_kobo") - row_int(s, "paid")).max(0))
        .sum())
}

// ---------------------------------------------------------------- payments

pub async fn get_fee_payment(db: &dyn Db, id: i64) -> Result<Option<FeePayment>, WordlessError> {
    let row = db
        .query_one(
            &format!("{} WHERE p.id = ? LIMIT 1", payment_select()),
            &[Param::Integer(id)],
        )
        .await?;
    Ok(row.as_ref().map(row_to_payment))
}

pub async fn get_fee_payment_by_reference(
    db: &dyn Db,
    reference: &str,
) -> Result<Option<FeePayment>, WordlessError> {
    let row = db
        .query_one(
            &format!("{} WHERE p.reference = ? LIMIT 1", payment_select()),
            &[Param::Text(reference.trim().to_string())],
        )
        .await?;
    Ok(row.as_ref().map(row_to_payment))
}

/// Start a payment: the server mints the reference and takes the
/// amount from the schedule — the browser never supplies an amount.
/// The payment stays `pending` until the server-side verify step.
pub async fn create_fee_payment(
    db: &dyn Db,
    site_id: i64,
    student_id: i64,
    fee_schedule_id: i64,
    provider: &str,
) -> Result<FeePayment, WordlessError> {
    if !matches!(provider, "mock" | "paystack" | "flutterwave") {
        return Err(bad_request("Provider must be mock, paystack or flutterwave."));
    }
    let student = get_student(db, student_id)
        .await?
        .ok_or_else(|| not_found("Student not found."))?;
    let schedule = get_fee_schedule(db, fee_schedule_id)
        .await?
        .ok_or_else(|| not_found("Fee schedule not found."))?;
    let balances = student_fee_balance(db, student_id, &student.session).await?;
    let outstanding = balances
        .iter()
        .find(|b| b.fee_schedule_id == fee_schedule_id)
        .map(|b| b.outstanding_kobo)
        .unwrap_or(0);
    if outstanding <= 0 {
        return Err(conflict("That fee is already paid in full.", "fee_already_paid"));
    }
    let now = now_iso();
    // Mint-and-insert with a retry: `reference` is UNIQUE, and two mints
    // in the same millisecond (same process) can no longer collide thanks
    // to the sequence in `mint_fee_reference`, but a second process could
    // still theoretically mint the same value — retry with a fresh
    // reference instead of surfacing a 409 to the payer.
    let mut last_unique_err: Option<WordlessError> = None;
    let mut inserted_id: Option<i64> = None;
    for _ in 0..5 {
        let reference = mint_fee_reference(student_id, fee_schedule_id);
        match exec_run(
            db,
            "INSERT INTO wl_edu_fee_payments (site_id, student_id, fee_schedule_id, reference, provider, amount_kobo, status, created_at) \
             VALUES (?, ?, ?, ?, ?, ?, 'pending', ?)",
            &[
                Param::Integer(site_id),
                Param::Integer(student_id),
                Param::Integer(fee_schedule_id),
                Param::Text(reference),
                Param::Text(provider.to_string()),
                Param::Integer(schedule.amount_kobo),
                Param::Text(now.clone()),
            ],
        )
        .await
        {
            Ok(meta) => {
                inserted_id = meta.last_row_id;
                break;
            }
            Err(e) if e.to_string().contains("UNIQUE") => {
                last_unique_err = Some(conflict(
                    "Payment reference collision — try again.",
                    "reference_taken",
                ));
            }
            Err(e) => return Err(WordlessError::from(e)),
        }
    }
    let id = match inserted_id {
        Some(id) => id,
        None => {
            return Err(last_unique_err.unwrap_or_else(|| {
                conflict("Payment reference collision — try again.", "reference_taken")
            }))
        }
    };
    get_fee_payment(db, id).await?.ok_or_else(|| not_found("Payment not found."))
}

fn receipt_no_for(reference: &str) -> String {
    format!("WL-RCT-{}", sha_hex(&format!("wl-receipt|{reference}"), 4))
}

async fn mark_payment_verified(
    db: &dyn Db,
    payment_id: i64,
) -> Result<FeePayment, WordlessError> {
    let payment = get_fee_payment(db, payment_id)
        .await?
        .ok_or_else(|| not_found("Payment not found."))?;
    let now = now_iso();
    exec_run(
        db,
        "UPDATE wl_edu_fee_payments SET status = 'verified', receipt_no = ?, verified_at = ? WHERE id = ?",
        &[
            Param::Text(receipt_no_for(&payment.reference)),
            Param::Text(now),
            Param::Integer(payment_id),
        ],
    )
    .await?;
    get_fee_payment(db, payment_id).await?.ok_or_else(|| not_found("Payment not found."))
}

/// Server-side verification of a payment.
///
/// * `mock`: verify against the server's own ledger — the row
///   exists, is still pending, and its amount equals the schedule's
///   amount. (The mock provider's ledger IS this table.)
/// * `paystack` / `flutterwave`: refused here — verification for
///   real providers happens only through the signed webhook
///   (`apply_webhook`). The browser cannot verify these.
pub async fn verify_fee_payment(
    db: &dyn Db,
    payment_id: i64,
) -> Result<FeePayment, WordlessError> {
    let payment = get_fee_payment(db, payment_id)
        .await?
        .ok_or_else(|| not_found("Payment not found."))?;
    if payment.status == "verified" {
        return Ok(payment);
    }
    if payment.status == "failed" {
        return Err(conflict("That payment already failed verification.", "payment_failed"));
    }
    match payment.provider.as_str() {
        "mock" => {
            let schedule = get_fee_schedule(db, payment.fee_schedule_id)
                .await?
                .ok_or_else(|| not_found("Fee schedule not found."))?;
            if payment.amount_kobo != schedule.amount_kobo {
                return Err(conflict(
                    "Payment amount does not match the fee schedule — refusing to verify.",
                    "amount_mismatch",
                ));
            }
            mark_payment_verified(db, payment_id).await
        }
        "paystack" | "flutterwave" => Err(WordlessError::new(
            "verify_via_webhook",
            409,
            "This payment is confirmed by the provider's signed webhook, not by the browser. Pay with the provider, then wait for the webhook — or check the receipt once it arrives.",
        )),
        _ => Err(bad_request("Unknown payment provider.")),
    }
}

/// Apply a provider webhook to a fee payment: verify the signature
/// with the existing commerce checks, then check the payload's
/// amount (Paystack: kobo; Flutterwave: naira, so × 100) and
/// currency (NGN) against the ledger row. Idempotent: an
/// already-verified payment is returned unchanged.
///
/// Returns `(payment, newly_verified, detail)`.
pub async fn apply_fee_webhook(
    db: &dyn Db,
    provider: &str,
    secrets: &PaymentSecrets,
    raw_body: &str,
    headers: &[(&str, &str)],
    now_unix_secs: i64,
) -> Result<(FeePayment, bool, String), WordlessError> {
    let result = verify_webhook(provider, secrets, raw_body, headers, now_unix_secs)?;
    if !result.valid {
        return Err(WordlessError::new("webhook_invalid", 400, &result.detail));
    }
    if !result.paid {
        return Err(WordlessError::new(
            "webhook_not_paid",
            200,
            &result.detail,
        ));
    }
    let reference = result.reference.clone().unwrap_or_default();
    if reference.is_empty() {
        return Err(bad_request("Webhook payload has no payment reference."));
    }
    let payment = get_fee_payment_by_reference(db, &reference)
        .await?
        .ok_or_else(|| not_found("No fee payment matches that reference."))?;
    if payment.status == "verified" {
        return Ok((payment, false, "Already verified.".to_string()));
    }
    // Amount + currency from the payload, checked against the ledger.
    let body: serde_json::Value = serde_json::from_str(raw_body).unwrap_or(serde_json::Value::Null);
    let data = body.get("data").cloned().unwrap_or(serde_json::Value::Null);
    let currency = data.get("currency").and_then(|v| v.as_str()).unwrap_or("");
    if currency != "NGN" {
        return Err(WordlessError::new(
            "webhook_currency_mismatch",
            400,
            &format!("Fee is in naira; the provider reported {currency}."),
        ));
    }
    let paid_kobo = match provider {
        "paystack" => data.get("amount").and_then(|v| v.as_i64()).unwrap_or(-1),
        "flutterwave" => data
            .get("amount")
            .and_then(|v| v.as_f64())
            .map(|a| (a * 100.0).round() as i64)
            .unwrap_or(-1),
        _ => -1,
    };
    if paid_kobo != payment.amount_kobo {
        return Err(WordlessError::new(
            "webhook_amount_mismatch",
            400,
            &format!(
                "Provider reported {} kobo for a {} kobo fee — refusing to verify.",
                paid_kobo, payment.amount_kobo
            ),
        ));
    }
    let payment = mark_payment_verified(db, payment.id).await?;
    Ok((payment, true, result.detail))
}

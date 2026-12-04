//! Domains in Settings (proposal p. 10; v3 P2) — subdomains on the
//! platform domain, safe renames, and custom domains.
//!
//! What works free, in P2:
//! - Claim a subdomain (`<label>.wordless.site`): live within
//!   seconds via Host-header routing (`resolve_domain_host`, wired
//!   into `resolve_site` as step 2).
//! - Rename: the old subdomain keeps redirecting for 90 days.
//! - Attach a custom domain: the screen shows the single DNS record
//!   to add and a live verification status, including a failure
//!   state that names which record is wrong.
//!
//! What is blocked on a paid decision (see
//! `docs/v3/P2-COMPLETION.md`): a custom domain only SERVES once the
//! platform maps the custom hostname to the Worker — Cloudflare for
//! SaaS, which the 20 Nov Q14 decision ruled OUT on cost. A custom
//! domain whose DNS record is correct therefore lands in
//! `dns_verified`, not `active`, with the reason stated in the
//! screen. Nothing here signs the user up for anything paid, and
//! the code never claims a custom domain is live.
//!
//! Pure logic over `wordless-db` — no Worker types, cargo-testable.
//! The DNS lookup itself (DNS-over-HTTPS) lives in the worker
//! (`routes_p2.rs`); this module interprets the lookup result
//! (`apply_dns_check`), so every verification state is unit-tested
//! here without the network.

use serde::{Deserialize, Serialize};
use wordless_db::{
    row::{row_int, row_opt_text, row_text},
    Db, Param, Row,
};
use wordless_kernel::{
    error::{bad_request, not_found, WordlessError},
    time::{iso_from_ms, ms_from_iso, now_iso, now_ms},
};

use crate::{get_site_by_slug, RESERVED_SLUGS};

/// The platform domain subdomains live on (proposal example:
/// `yourschool.wordless.site`). Override with env
/// `WORDLESS_PLATFORM_DOMAIN` (the worker reads it; see
/// `wordless-worker/src/lib.rs`).
pub const PLATFORM_DOMAIN_DEFAULT: &str = "wordless.site";

/// How long an old subdomain redirects after a rename (proposal p. 10).
pub const REDIRECT_DAYS: u64 = 90;
const REDIRECT_MS: u64 = REDIRECT_DAYS * 86_400_000;

/// Subdomain labels that can never be claimed: infrastructure names
/// plus the multisite path-reserved words (a subdomain label also
/// resolves as a site slug when the network domain is set).
pub const RESERVED_SUBDOMAIN_LABELS: [&str; 11] = [
    "www", "mail", "ftp", "smtp", "pop", "imap", "staging", "app",
    "cdn", "static", "assets",
];

/// A `wl_domains` row.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Domain {
    pub id: i64,
    pub site_id: i64,
    pub kind: String,
    pub hostname: String,
    pub status: String,
    pub redirect_to: Option<String>,
    pub redirect_until: Option<String>,
    pub dns_expected: Option<String>,
    pub dns_found: Option<String>,
    pub last_checked_at: Option<String>,
    pub check_error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

pub fn row_to_domain(row: &Row) -> Domain {
    Domain {
        id: row_int(row, "id"),
        site_id: row_int(row, "site_id"),
        kind: row_text(row, "kind"),
        hostname: row_text(row, "hostname"),
        status: row_text(row, "status"),
        redirect_to: row_opt_text(row, "redirect_to"),
        redirect_until: row_opt_text(row, "redirect_until"),
        dns_expected: row_opt_text(row, "dns_expected"),
        dns_found: row_opt_text(row, "dns_found"),
        last_checked_at: row_opt_text(row, "last_checked_at"),
        check_error: row_opt_text(row, "check_error"),
        created_at: row_text(row, "created_at"),
        updated_at: row_text(row, "updated_at"),
    }
}

/// The outcome of resolving a request Host against `wl_domains`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainResolution {
    /// No domain row matches this host.
    None,
    /// An active subdomain/custom domain routes to this site.
    Site { site_id: i64 },
    /// An old subdomain, still inside its 90-day redirect window:
    /// redirect to this host.
    Redirect { to_host: String },
}

/// The outcome of a DNS lookup for a custom domain's expected
/// record (fetched by the caller over DNS-over-HTTPS; interpreted
/// here so the state machine is unit-testable without the network).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DnsLookup {
    /// The CNAME answer values (each as returned, usually with a
    /// trailing dot).
    Found(Vec<String>),
    /// The name resolves but has no CNAME record.
    NotFound,
    /// DNS could not be reached at all — the row is left alone and
    /// the failure is recorded on `check_error`.
    Unreachable(String),
}

/// Validate a subdomain label: lowercase letters, digits and
/// hyphens, 1–63 chars, not reserved, not starting/ending with a
/// hyphen.
pub fn validate_subdomain_label(raw: &str) -> Result<String, WordlessError> {
    let label = raw.trim().to_ascii_lowercase();
    if label.is_empty() || label.len() > 63 {
        return Err(bad_request("Subdomain must be 1-63 characters."));
    }
    if label.starts_with('-') || label.ends_with('-') {
        return Err(bad_request("Subdomain must not start or end with a hyphen."));
    }
    if !label
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(bad_request(
            "Subdomain may only contain lowercase letters, digits and hyphens.",
        ));
    }
    if RESERVED_SUBDOMAIN_LABELS.contains(&label.as_str())
        || RESERVED_SLUGS.contains(&label.as_str())
    {
        return Err(bad_request(&format!(
            "\"{label}\" is a reserved word and cannot be a subdomain."
        )));
    }
    Ok(label)
}

/// `label` on the platform domain, e.g. `yourschool.wordless.site`.
pub fn platform_hostname(label: &str, platform_domain: &str) -> String {
    format!("{label}.{platform_domain}")
}

/// Validate a custom domain hostname: a real DNS name with at least
/// one dot, labels 1–63 chars, total ≤ 253, never the platform
/// domain itself or one of its subdomains, never an IP address.
pub fn validate_custom_hostname(raw: &str, platform_domain: &str) -> Result<String, WordlessError> {
    let host = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || host.len() > 253 {
        return Err(bad_request("Domain must be 1-253 characters."));
    }
    if host == platform_domain || host.ends_with(&format!(".{platform_domain}")) {
        return Err(bad_request(
            "That is a platform subdomain, not a custom domain — claim it as a subdomain instead.",
        ));
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return Err(bad_request("Enter a full domain, e.g. yourschool.org."));
    }
    for label in &labels {
        if label.is_empty()
            || label.len() > 63
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err(bad_request(&format!(
                "Domain label \"{label}\" is not valid."
            )));
        }
    }
    if labels.iter().all(|l| l.bytes().all(|b| b.is_ascii_digit())) {
        return Err(bad_request("An IP address is not a domain."));
    }
    if labels[labels.len() - 1].len() < 2 {
        return Err(bad_request("The domain needs a real ending, e.g. .org or .com."));
    }
    Ok(host)
}

/// The single DNS record a custom domain needs: a CNAME to the
/// platform domain. This is the record the Settings screen shows.
pub fn dns_expected_record(hostname: &str, platform_domain: &str) -> String {
    format!("CNAME {hostname} -> {platform_domain}")
}

/// Normalise a DNS name for comparison: lowercase, one trailing dot.
fn normalise_dns_name(name: &str) -> String {
    let n = name.trim().to_ascii_lowercase();
    if n.ends_with('.') {
        n
    } else {
        format!("{n}.")
    }
}

/// Look a domain row up by hostname (exact, case-insensitive).
pub async fn get_domain_by_hostname(
    db: &dyn Db,
    hostname: &str,
) -> Result<Option<Domain>, WordlessError> {
    let row = db
        .query_one(
            "SELECT * FROM wl_domains WHERE hostname = ? LIMIT 1",
            &[Param::Text(hostname.to_ascii_lowercase())],
        )
        .await?;
    Ok(row.as_ref().map(row_to_domain))
}

pub async fn get_domain(
    db: &dyn Db,
    site_id: i64,
    domain_id: i64,
) -> Result<Option<Domain>, WordlessError> {
    let row = db
        .query_one(
            "SELECT * FROM wl_domains WHERE id = ? AND site_id = ? LIMIT 1",
            &[Param::Integer(domain_id), Param::Integer(site_id)],
        )
        .await?;
    Ok(row.as_ref().map(row_to_domain))
}

/// All domains for one site, newest first.
pub async fn list_domains(db: &dyn Db, site_id: i64) -> Result<Vec<Domain>, WordlessError> {
    let rows = db
        .query_all(
            "SELECT * FROM wl_domains WHERE site_id = ? ORDER BY id DESC",
            &[Param::Integer(site_id)],
        )
        .await?;
    Ok(rows.iter().map(row_to_domain).collect())
}

/// Every domain on the network (network-admin list).
pub async fn list_all_domains(db: &dyn Db) -> Result<Vec<Domain>, WordlessError> {
    let rows = db
        .query_all("SELECT * FROM wl_domains ORDER BY site_id ASC, id DESC", &[])
        .await?;
    Ok(rows.iter().map(row_to_domain).collect())
}

/// The site's current live subdomain row, if it has one.
pub async fn active_subdomain(
    db: &dyn Db,
    site_id: i64,
) -> Result<Option<Domain>, WordlessError> {
    let row = db
        .query_one(
            "SELECT * FROM wl_domains WHERE site_id = ? AND kind = 'subdomain' AND status = 'active' LIMIT 1",
            &[Param::Integer(site_id)],
        )
        .await?;
    Ok(row.as_ref().map(row_to_domain))
}

/// Availability for a subdomain label: free, or the reason it is not.
/// A redirect row counts as taken until its 90 days expire; an
/// expired redirect frees the name. A label matching another site's
/// slug is taken too (the two namespaces share resolution).
pub async fn check_subdomain_available(
    db: &dyn Db,
    site_id: i64,
    label: &str,
    platform_domain: &str,
) -> Result<(bool, Option<String>), WordlessError> {
    let label = validate_subdomain_label(label)?;
    let hostname = platform_hostname(&label, platform_domain);
    if let Some(row) = get_domain_by_hostname(db, &hostname).await? {
        if row.status == "redirect" {
            let expired = row
                .redirect_until
                .as_deref()
                .and_then(ms_from_iso)
                .map(|until| until <= now_ms())
                .unwrap_or(false);
            if expired {
                return Ok((true, None));
            }
            return Ok((
                false,
                Some(format!(
                    "\"{label}\" was renamed away and still redirects until {} — it frees up after that.",
                    row.redirect_until.clone().unwrap_or_default()
                )),
            ));
        }
        return Ok((false, Some(format!("\"{label}\" is already taken."))));
    }
    if let Some(site) = get_site_by_slug(db, &label).await? {
        if site.id != site_id {
            return Ok((
                false,
                Some(format!("\"{label}\" is already used by another site.")),
            ));
        }
    }
    Ok((true, None))
}

/// Claim a subdomain for a site: the site is live at
/// `<label>.<platform_domain>` as soon as the row exists (Host
/// routing reads it on the next request). One live subdomain per
/// site — to change it, rename instead of claiming another.
/// Reclaiming your own old name: if the target hostname has a
/// redirect row belonging to THIS site (a previous rename of this
/// site), drop it — the new active row replaces it, so renaming back
/// to a name you just renamed away works instead of waiting 90 days.
/// A redirect row of ANOTHER site is left alone, and the availability
/// check below refuses it with the right reason. (P2 fix, 4 Dec 2026:
/// the first version refused the rename with "was renamed away and
/// still redirects" even when the redirect was the site's own.)
async fn drop_own_redirect(
    db: &dyn Db,
    site_id: i64,
    hostname: &str,
) -> Result<(), WordlessError> {
    db.exec(
        "DELETE FROM wl_domains WHERE hostname = ? AND site_id = ? AND status = 'redirect'",
        &[Param::Text(hostname.to_string()), Param::Integer(site_id)],
    )
    .await?;
    Ok(())
}

pub async fn claim_subdomain(
    db: &dyn Db,
    site_id: i64,
    label: &str,
    platform_domain: &str,
) -> Result<Domain, WordlessError> {
    let label = validate_subdomain_label(label)?;
    let hostname = platform_hostname(&label, platform_domain);
    drop_own_redirect(db, site_id, &hostname).await?;
    let (available, reason) = check_subdomain_available(db, site_id, &label, platform_domain).await?;
    if !available {
        return Err(bad_request(&reason.unwrap_or_else(|| "That subdomain is not available.".to_string())));
    }
    if active_subdomain(db, site_id).await?.is_some() {
        return Err(bad_request(
            "This site already has a subdomain — rename it from the Domains screen instead of claiming another.",
        ));
    }
    let hostname = platform_hostname(&label, platform_domain);
    // An expired redirect row holds the hostname's UNIQUE slot; its
    // 90 days are over, so it can go.
    db.exec(
        "DELETE FROM wl_domains WHERE hostname = ? AND status = 'redirect'",
        &[Param::Text(hostname.clone())],
    )
    .await?;
    let now = now_iso();
    let meta = db
        .exec(
            "INSERT INTO wl_domains (site_id, kind, hostname, status, created_at, updated_at) VALUES (?, 'subdomain', ?, 'active', ?, ?)",
            &[
                Param::Integer(site_id),
                Param::Text(hostname),
                Param::Text(now.clone()),
                Param::Text(now),
            ],
        )
        .await?;
    let id = meta.last_row_id.ok_or_else(|| {
        WordlessError::new("internal_error", 500, "Subdomain insert returned no id.")
    })?;
    get_domain(db, site_id, id)
        .await?
        .ok_or_else(|| WordlessError::new("internal_error", 500, "Subdomain vanished after insert."))
}

/// Rename a site's subdomain: the new name goes live at once, and
/// the old name redirects to it for 90 days. Returns
/// `(new_domain, old_domain_as_redirect)`.
pub async fn rename_subdomain(
    db: &dyn Db,
    site_id: i64,
    new_label: &str,
    platform_domain: &str,
) -> Result<(Domain, Domain), WordlessError> {
    let current = active_subdomain(db, site_id)
        .await?
        .ok_or_else(|| bad_request("This site has no subdomain yet — claim one first."))?;
    let label = validate_subdomain_label(new_label)?;
    if platform_hostname(&label, platform_domain) == current.hostname {
        return Err(bad_request("That is already this site's subdomain."));
    }
    // Renaming back to the site's own just-renamed-away name drops
    // that redirect row first (see drop_own_redirect).
    drop_own_redirect(db, site_id, &platform_hostname(&label, platform_domain)).await?;
    let (available, reason) =
        check_subdomain_available(db, site_id, &label, platform_domain).await?;
    if !available {
        return Err(bad_request(&reason.unwrap_or_else(|| "That subdomain is not available.".to_string())));
    }
    let new_hostname = platform_hostname(&label, platform_domain);
    let now = now_iso();
    let redirect_until = iso_from_ms(now_ms() + REDIRECT_MS);
    // New row first (so the site is never without a name), then flip
    // the old row to a redirect.
    let meta = db
        .exec(
            "INSERT INTO wl_domains (site_id, kind, hostname, status, created_at, updated_at) VALUES (?, 'subdomain', ?, 'active', ?, ?)",
            &[
                Param::Integer(site_id),
                Param::Text(new_hostname.clone()),
                Param::Text(now.clone()),
                Param::Text(now.clone()),
            ],
        )
        .await?;
    let new_id = meta.last_row_id.ok_or_else(|| {
        WordlessError::new("internal_error", 500, "Subdomain insert returned no id.")
    })?;
    db.exec(
        "UPDATE wl_domains SET status = 'redirect', redirect_to = ?, redirect_until = ?, updated_at = ? WHERE id = ?",
        &[
            Param::Text(new_hostname.clone()),
            Param::Text(redirect_until),
            Param::Text(now),
            Param::Integer(current.id),
        ],
    )
    .await?;
    let new_domain = get_domain(db, site_id, new_id)
        .await?
        .ok_or_else(|| WordlessError::new("internal_error", 500, "Subdomain vanished after insert."))?;
    let old_domain = get_domain(db, site_id, current.id)
        .await?
        .ok_or_else(|| WordlessError::new("internal_error", 500, "Old subdomain vanished after rename."))?;
    Ok((new_domain, old_domain))
}

/// Attach a custom domain: the owner adds one DNS record (see
/// `dns_expected_record`) and the screen verifies it. The row
/// starts `pending_verification`; verification moves it to
/// `dns_verified` (DNS right, platform mapping still needed) or
/// `failed` (DNS answered with a different record — `dns_found`
/// names it).
pub async fn attach_custom_domain(
    db: &dyn Db,
    site_id: i64,
    hostname: &str,
    platform_domain: &str,
) -> Result<Domain, WordlessError> {
    let hostname = validate_custom_hostname(hostname, platform_domain)?;
    if get_domain_by_hostname(db, &hostname).await?.is_some() {
        return Err(bad_request(&format!("\"{hostname}\" is already attached to a site.")));
    }
    let now = now_iso();
    let expected = dns_expected_record(&hostname, platform_domain);
    let meta = db
        .exec(
            "INSERT INTO wl_domains (site_id, kind, hostname, status, dns_expected, created_at, updated_at) VALUES (?, 'custom', ?, 'pending_verification', ?, ?, ?)",
            &[
                Param::Integer(site_id),
                Param::Text(hostname),
                Param::Text(expected),
                Param::Text(now.clone()),
                Param::Text(now),
            ],
        )
        .await?;
    let id = meta.last_row_id.ok_or_else(|| {
        WordlessError::new("internal_error", 500, "Domain insert returned no id.")
    })?;
    get_domain(db, site_id, id)
        .await?
        .ok_or_else(|| WordlessError::new("internal_error", 500, "Domain vanished after insert."))
}

/// Apply a DNS lookup result to a custom-domain row (the verify step).
/// Returns the updated row. The expected record is the CNAME to the
/// platform domain stored in `dns_expected`.
pub async fn apply_dns_check(
    db: &dyn Db,
    site_id: i64,
    domain_id: i64,
    platform_domain: &str,
    lookup: &DnsLookup,
) -> Result<Domain, WordlessError> {
    let domain = get_domain(db, site_id, domain_id)
        .await?
        .ok_or_else(|| not_found("Domain not found."))?;
    if domain.kind != "custom" {
        return Err(bad_request("Only a custom domain can be verified — subdomains are live as soon as they are claimed."));
    }
    let now = now_iso();
    let expected_target = normalise_dns_name(platform_domain);
    match lookup {
        DnsLookup::Unreachable(err) => {
            // DNS could not be reached: the status does not move, and
            // the failure is recorded honestly instead of pretending
            // the record is wrong.
            db.exec(
                "UPDATE wl_domains SET check_error = ?, last_checked_at = ?, updated_at = ? WHERE id = ? AND site_id = ?",
                &[
                    Param::Text(format!("Could not reach DNS to check the record: {err}")),
                    Param::Text(now.clone()),
                    Param::Text(now),
                    Param::Integer(domain_id),
                    Param::Integer(site_id),
                ],
            )
            .await?;
        }
        DnsLookup::NotFound => {
            db.exec(
                "UPDATE wl_domains SET status = 'pending_verification', dns_found = NULL, check_error = NULL, last_checked_at = ?, updated_at = ? WHERE id = ? AND site_id = ?",
                &[
                    Param::Text(now.clone()),
                    Param::Text(now),
                    Param::Integer(domain_id),
                    Param::Integer(site_id),
                ],
            )
            .await?;
        }
        DnsLookup::Found(values) => {
            let found = values.join(", ");
            let matches = values
                .iter()
                .any(|v| normalise_dns_name(v) == expected_target);
            if matches {
                // DNS is right. The domain still does not SERVE until
                // the platform maps the custom hostname (Cloudflare
                // for SaaS — paid, undecided), so the status is
                // `dns_verified`, not `active`.
                db.exec(
                    "UPDATE wl_domains SET status = 'dns_verified', dns_found = ?, check_error = NULL, last_checked_at = ?, updated_at = ? WHERE id = ? AND site_id = ?",
                    &[
                        Param::Text(found),
                        Param::Text(now.clone()),
                        Param::Text(now),
                        Param::Integer(domain_id),
                        Param::Integer(site_id),
                    ],
                )
                .await?;
            } else {
                db.exec(
                    "UPDATE wl_domains SET status = 'failed', dns_found = ?, check_error = NULL, last_checked_at = ?, updated_at = ? WHERE id = ? AND site_id = ?",
                    &[
                        Param::Text(found),
                        Param::Text(now.clone()),
                        Param::Text(now),
                        Param::Integer(domain_id),
                        Param::Integer(site_id),
                    ],
                )
                .await?;
            }
        }
    }
    get_domain(db, site_id, domain_id)
        .await?
        .ok_or_else(|| WordlessError::new("internal_error", 500, "Domain vanished after verification."))
}

/// Delete a domain row. Deleting an active subdomain takes the site
/// off that hostname; deleting a redirect ends the redirect early.
pub async fn delete_domain(
    db: &dyn Db,
    site_id: i64,
    domain_id: i64,
) -> Result<bool, WordlessError> {
    let meta = db
        .exec(
            "DELETE FROM wl_domains WHERE id = ? AND site_id = ?",
            &[Param::Integer(domain_id), Param::Integer(site_id)],
        )
        .await?;
    Ok(meta.changes > 0)
}

/// Host-header resolution against `wl_domains`: active rows route,
/// live redirects redirect, everything else falls through to the
/// other resolution steps. Never errors on a missing table (a
/// pre-P2 database simply has no domain rows).
pub async fn resolve_domain_host(db: &dyn Db, host: &str) -> DomainResolution {
    let host = host.split(':').next().unwrap_or("").to_ascii_lowercase();
    let Ok(Some(row)) = get_domain_by_hostname(db, &host).await else {
        return DomainResolution::None;
    };
    match row.status.as_str() {
        "active" => DomainResolution::Site { site_id: row.site_id },
        "redirect" => {
            let live = row
                .redirect_until
                .as_deref()
                .and_then(ms_from_iso)
                .map(|until| until > now_ms())
                .unwrap_or(false);
            match (live, row.redirect_to) {
                (true, Some(to)) => DomainResolution::Redirect { to_host: to },
                _ => DomainResolution::None,
            }
        }
        _ => DomainResolution::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::MemDb;
    use futures_executor::block_on;

    fn db() -> MemDb {
        MemDb::new()
    }

    #[test]
    fn subdomain_label_validation() {
        assert_eq!(validate_subdomain_label("Faith-Love2").unwrap(), "faith-love2");
        assert!(validate_subdomain_label("www").is_err());
        assert!(validate_subdomain_label("api").is_err());
        assert!(validate_subdomain_label("admin").is_err());
        assert!(validate_subdomain_label("-news").is_err());
        assert!(validate_subdomain_label("news-").is_err());
        assert!(validate_subdomain_label("my site").is_err());
        assert!(validate_subdomain_label("").is_err());
        assert!(validate_subdomain_label(&"a".repeat(64)).is_err());
    }

    #[test]
    fn custom_hostname_validation() {
        assert_eq!(
            validate_custom_hostname("FaithAndLove.org", "wordless.site").unwrap(),
            "faithandlove.org"
        );
        assert!(validate_custom_hostname("wordless.site", "wordless.site").is_err());
        assert!(validate_custom_hostname("x.wordless.site", "wordless.site").is_err());
        assert!(validate_custom_hostname("notadomain", "wordless.site").is_err());
        assert!(validate_custom_hostname("192.168.0.1", "wordless.site").is_err());
        assert!(validate_custom_hostname("-bad.org", "wordless.site").is_err());
    }

    #[test]
    fn claim_rename_redirect_90_days() {
        let db = db();
        block_on(async {
            // Claim on site 1 (main site).
            let d = claim_subdomain(&db, 1, "yourschool", "wordless.site").await.unwrap();
            assert_eq!(d.hostname, "yourschool.wordless.site");
            assert_eq!(d.status, "active");
            // Second claim for the same site is refused (rename instead).
            assert!(claim_subdomain(&db, 1, "other", "wordless.site").await.is_err());
            // Taken for other sites.
            let (free, _) = check_subdomain_available(&db, 2, "yourschool", "wordless.site").await.unwrap();
            assert!(!free);
            let (free, _) = check_subdomain_available(&db, 2, "newschool", "wordless.site").await.unwrap();
            assert!(free);
            // Host routing: the subdomain resolves to site 1.
            assert_eq!(
                resolve_domain_host(&db, "yourschool.wordless.site").await,
                DomainResolution::Site { site_id: 1 }
            );
            // Rename: new name live at once, old name redirects 90 days.
            let (new_d, old_d) = rename_subdomain(&db, 1, "ourschool", "wordless.site").await.unwrap();
            assert_eq!(new_d.hostname, "ourschool.wordless.site");
            assert_eq!(old_d.status, "redirect");
            assert_eq!(old_d.redirect_to.as_deref(), Some("ourschool.wordless.site"));
            let until = ms_from_iso(old_d.redirect_until.as_deref().unwrap()).unwrap();
            let days = (until - now_ms()) as f64 / 86_400_000.0;
            assert!(days > 89.0 && days <= 90.0, "redirect lasts {days} days");
            assert_eq!(
                resolve_domain_host(&db, "yourschool.wordless.site").await,
                DomainResolution::Redirect { to_host: "ourschool.wordless.site".to_string() }
            );
            assert_eq!(
                resolve_domain_host(&db, "ourschool.wordless.site").await,
                DomainResolution::Site { site_id: 1 }
            );
            // Renaming to the current name is refused.
            assert!(rename_subdomain(&db, 1, "ourschool", "wordless.site").await.is_err());
            // Renaming BACK to the site's own just-renamed-away name
            // works (P2 fix): the old redirect row is dropped and the
            // name is live again at once; the other name now redirects.
            let (back_d, back_old) = rename_subdomain(&db, 1, "yourschool", "wordless.site").await.unwrap();
            assert_eq!(back_d.hostname, "yourschool.wordless.site");
            assert_eq!(back_d.status, "active");
            assert_eq!(back_old.hostname, "ourschool.wordless.site");
            assert_eq!(back_old.status, "redirect");
            assert_eq!(back_old.redirect_to.as_deref(), Some("yourschool.wordless.site"));
            assert_eq!(
                resolve_domain_host(&db, "yourschool.wordless.site").await,
                DomainResolution::Site { site_id: 1 }
            );
            assert_eq!(
                resolve_domain_host(&db, "ourschool.wordless.site").await,
                DomainResolution::Redirect { to_host: "yourschool.wordless.site".to_string() }
            );
            // Another site still cannot take either live name.
            let (free, _) = check_subdomain_available(&db, 2, "yourschool", "wordless.site").await.unwrap();
            assert!(!free);
            let (free, _) = check_subdomain_available(&db, 2, "ourschool", "wordless.site").await.unwrap();
            assert!(!free);
        });
    }

    #[test]
    fn custom_domain_verification_states() {
        let db = db();
        block_on(async {
            let d = attach_custom_domain(&db, 1, "faithandlove.org", "wordless.site").await.unwrap();
            assert_eq!(d.status, "pending_verification");
            assert_eq!(d.dns_expected.as_deref(), Some("CNAME faithandlove.org -> wordless.site"));
            // No CNAME record yet: stays pending, and the screen can
            // say so instead of showing a silent "pending".
            let d = apply_dns_check(&db, 1, d.id, "wordless.site", &DnsLookup::NotFound).await.unwrap();
            assert_eq!(d.status, "pending_verification");
            assert!(d.dns_found.is_none());
            // Wrong record: failed, and dns_found names what is there.
            let d = apply_dns_check(
                &db, 1, d.id, "wordless.site",
                &DnsLookup::Found(vec!["other-host.example.net.".to_string()]),
            )
            .await
            .unwrap();
            assert_eq!(d.status, "failed");
            assert_eq!(d.dns_found.as_deref(), Some("other-host.example.net."));
            // Right record: dns_verified — NOT active, because the
            // platform mapping (Cloudflare for SaaS) is undecided.
            let d = apply_dns_check(
                &db, 1, d.id, "wordless.site",
                &DnsLookup::Found(vec!["wordless.site.".to_string()]),
            )
            .await
            .unwrap();
            assert_eq!(d.status, "dns_verified");
            assert_eq!(d.dns_found.as_deref(), Some("wordless.site."));
            // DNS unreachable: status does not move; the failure is recorded.
            let d = apply_dns_check(
                &db, 1, d.id, "wordless.site",
                &DnsLookup::Unreachable("network error".to_string()),
            )
            .await
            .unwrap();
            assert_eq!(d.status, "dns_verified");
            assert!(d.check_error.as_deref().unwrap().contains("Could not reach DNS"));
            // A custom domain never routes until it is active.
            assert_eq!(resolve_domain_host(&db, "faithandlove.org").await, DomainResolution::None);
            // A subdomain cannot be "verified" — it is live on claim.
            let s = claim_subdomain(&db, 1, "school2", "wordless.site").await.unwrap();
            assert!(apply_dns_check(&db, 1, s.id, "wordless.site", &DnsLookup::NotFound).await.is_err());
        });
    }

    #[test]
    fn delete_domain_ends_redirect() {
        let db = db();
        block_on(async {
            claim_subdomain(&db, 1, "todelete", "wordless.site").await.unwrap();
            let (new_d, old_d) = rename_subdomain(&db, 1, "kept", "wordless.site").await.unwrap();
            assert_eq!(
                resolve_domain_host(&db, "todelete.wordless.site").await,
                DomainResolution::Redirect { to_host: "kept.wordless.site".to_string() }
            );
            assert!(delete_domain(&db, 1, old_d.id).await.unwrap());
            assert_eq!(resolve_domain_host(&db, "todelete.wordless.site").await, DomainResolution::None);
            assert!(delete_domain(&db, 1, new_d.id).await.unwrap());
            assert!(!delete_domain(&db, 1, new_d.id).await.unwrap());
        });
    }
}

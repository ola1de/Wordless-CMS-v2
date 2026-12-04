# WORDLESS v3 — Mail Decision Record (integration pass)

**Date:** 2026-12-04. **Scope:** decisions only — no code, no keys, no
purchases, nothing provisioned. The Mail kernel service itself is
documented in `docs/v3/MAIL-COMPLETION.md`; this note records what is
decided, what is still open, and what must happen before any live
email is sent.

## 1. Test Mode stays the default on staging

Mail's default provider is **Mock (Test Mode)**: it logs the mail and
never delivers it, explicitly, never as a silent fallback
(`crates/wordless-mail/src/settings.rs` — `defaults_to_mock_test_mode`).
Staging ships with no provider key, so staging stays in Test Mode
until the owner deliberately adds one. That is the safe default, not
an oversight: a staging site must never send real mail to real
customers by accident. Test Mode is also what the acceptance runs
prove against (the mail-queue checks assert a row was queued, not
that an inbox received anything).

## 2. Resend is the recommended first API provider

When the owner is ready for live mail, the first provider to try is
**Resend**: one HTTPS API call, one API key (`MAIL_API_KEY`), the
simplest payload of the five named providers (Resend, SendGrid,
Mailgun, Brevo, Postmark — all selectable in Settings > Mail with no
code change). Resend's free tier is 100 emails/day, 3,000/month
(`crates/wordless-mail/src/providers.rs`), which covers a school or
small shop's transactional mail. The other providers stay available
in the same Settings > Mail wizard; switching provider switches all
three suites at once with no code change (proven by the mail unit
tests).

## 3. Cloudflare Email Sending needs the Paid plan for arbitrary recipients

Cloudflare Email Sending (public beta, April 2026) is a REST API the
Worker can call, and it is wired as a provider in Settings > Mail —
but it needs the **Workers Paid plan for arbitrary recipients** and a
domain on Cloudflare DNS. It is therefore NOT the default path, and
not a free-tier path. It becomes an option only if the site is already
on the Paid plan for another reason.

## 4. SMTP is relay-only — direct SMTP from a Worker is impossible

Cloudflare Workers run in V8 isolates with **no raw TCP sockets**, so
direct SMTP from the Worker is not possible — no library, no
`nodejs_compat` shim, no workaround changes that; a shim only moves
the failure from build time to connect time. The SMTP provider in
Settings > Mail is therefore a **relay path**: the owner enters host /
port / TLS / username / password **plus an HTTP-to-SMTP relay URL**,
and the Worker POSTs the message as JSON to the relay over HTTPS. With
no relay URL, the SMTP provider reports `Failed` with the exact reason
("Workers cannot open SMTP connections directly") and queues the mail
— it never pretends to send. If the owner already has SMTP
credentials they want to keep using, the relay is the way to keep
them; running a tiny relay is owner-hosted work, not something this
pass provisions.

## 5. A real provider key is needed before any live send

No live email has been sent from this codebase: there is no real
provider key in this VM, and the echo-server acceptance proof covers
the HTTP send path (same `fetch`, same payload shape), not a provider
account. Before any live send, the owner must:

1. Pick a provider (§2 — Resend first).
2. Create the account/key in the provider's own dashboard (never
   pasted into chat, never committed, never invented here).
3. Provision it as a Worker secret (`wrangler secret put MAIL_API_KEY`,
   or the Cloudflare dashboard) — the Mail page shows the exact
   command and set/not-set state; the dashboard cannot write a
   Worker secret itself in v3.0.
4. Send one real test email per provider from Settings > Mail and
   confirm it lands (Test Connection reports the exact failure
   otherwise).

Until then, every mail action still works end-to-end (queued, visible
in Mail, retried on the 5-minute sweep) — it just never leaves Test
Mode. No key was invented, bought, or provisioned in this pass.

## 6. Custom domains — do NOT buy Cloudflare for SaaS

Serving a site on a custom hostname needs Cloudflare for SaaS (custom
hostnames), a **paid add-on** — that purchase is NOT made in this
pass and is not decided here. What works free today, and stays free:

- **Platform subdomains** (`<site>.wordless.site` or the platform
  domain): a site serves on its subdomain with no purchase.
- **DNS verification for a custom domain**: the owner attaches a
  custom domain in Sites, adds the single DNS record shown, and the
  site reaches `dns_verified` — the DNS is right and the domain is
  recorded. That state is honest: it means "DNS right, platform
  mapping still needed", never "live".

Serving on a custom hostname stays **undecided / pending the user's
paid decision** (P2 §5, P3 open item 5). Until the user decides and
pays, a `dns_verified` custom domain shows exactly that status, and
the code never claims it is live (`crates/wordless-multisite/src/domains.rs`).

## 7. Open decisions (for the user, not this pass)

1. **Live provider + key on staging** (Resend first, §2 + §5) — then
   one real test email, and the acceptance script's mock/echo proof
   becomes a live proof.
2. **Custom-hostname serving** (§6) — Cloudflare for SaaS, paid;
   undecided.
3. **Secrets provisioning** (Mail §5 decision 2) — dashboard
   provisioning vs `wrangler secret put`; no dashboard secret flow
   until decided.
4. **Live DNS verification** — DNS-over-HTTPS lookup from the Worker,
   or keep the owner confirmation ("I added these records").
5. **Caps** — defaults 500 sent/day/site, 100/day/plugin; keep or
   change per site size.

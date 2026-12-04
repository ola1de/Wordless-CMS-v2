//! SPF / DKIM / DMARC guidance for the from-domain.
//!
//! The Worker cannot check DNS itself (no DNS API in the runtime,
//! and a `fetch()` to a DNS-over-HTTPS resolver would be a guess at
//! the resolver's answer, not the domain's records). So this module
//! does the honest half: it tells the owner exactly which records to
//! add for their from-domain and their provider, and the dashboard
//! shows the domain as **not verified** until the owner confirms the
//! records are in place. The "verified" flag is the owner's
//! confirmation (stored in settings as `dnsVerified` — set only from
//! the dashboard button "I added these records"), never an invented
//! live check. A future step can verify for real via a DNS-over-HTTPS
//! lookup from the Worker; that is recorded as an open item, not
//! claimed here.

use serde::{Deserialize, Serialize};

use crate::settings::MailSettings;

/// One DNS record the owner should add.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsRecord {
    /// `TXT`, `CNAME`, …
    pub record_type: &'static str,
    /// Host, e.g. `@` or `mail._domainkey`.
    pub host: String,
    /// The record value.
    pub value: String,
    /// Why this record exists, in plain language.
    pub purpose: &'static str,
}

/// The guidance for one from-domain + provider.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsGuidance {
    /// The from-domain, or "" when no from-address is set.
    pub domain: String,
    /// Records to add at the registrar/DNS host.
    pub records: Vec<DnsRecord>,
    /// Whether the owner has confirmed the records are in place.
    /// Never auto-detected in v3.0 (see module docs).
    pub verified: bool,
    /// Plain-language note shown under the records.
    pub note: String,
}

/// Build the SPF/DKIM/DMARC guidance for the configured provider
/// and from-domain. Pure — no I/O, no live DNS check is claimed.
pub fn dns_guidance(settings: &MailSettings, dns_verified: bool) -> DnsGuidance {
    let domain = settings.from_domain();
    if domain.is_empty() {
        return DnsGuidance {
            domain: String::new(),
            records: vec![],
            verified: false,
            note: "Set a from-address in Settings > Mail first — the guidance is built from its domain.".to_string(),
        };
    }
    let spf_include = match settings.provider.as_str() {
        "resend" => "include:_spf.resend.com",
        "sendgrid" => "include:sendgrid.net",
        "mailgun" => "include:mailgun.org",
        "brevo" => "include:spf.brevo.com",
        "postmark" => "include:spf.mtasv.net",
        "cloudflare" => "include:_spf.mx.cloudflare.net",
        _ => "include:_spf.example.com",
    };
    let mut records = vec![
        DnsRecord {
            record_type: "TXT",
            host: "@".to_string(),
            value: format!("v=spf1 {spf_include} -all"),
            purpose: "SPF: tells receivers which servers may send mail for your domain.",
        },
        DnsRecord {
            record_type: "TXT",
            host: "_dmarc".to_string(),
            value: format!("v=DMARC1; p=none; rua=mailto:dmarc@{domain}"),
            purpose: "DMARC: tells receivers what to do with mail that fails SPF/DKIM, and where to send reports. Start at p=none, move to quarantine/reject later.",
        },
    ];
    match settings.provider.as_str() {
        "resend" => records.push(DnsRecord {
            record_type: "TXT",
            host: "resend._domainkey".to_string(),
            value: "Resend gives you this value in its dashboard (Domains → your domain → DKIM). Paste it exactly.".to_string(),
            purpose: "DKIM: a signature that proves the mail really came from your domain.",
        }),
        "sendgrid" => records.push(DnsRecord {
            record_type: "CNAME",
            host: "s1._domainkey".to_string(),
            value: "s1.domainkey.u0000000.wl000.sendgrid.net — SendGrid shows the exact value when you authenticate the domain.".to_string(),
            purpose: "DKIM: a signature that proves the mail really came from your domain.",
        }),
        "mailgun" => records.push(DnsRecord {
            record_type: "TXT",
            host: "mailo._domainkey".to_string(),
            value: "Mailgun gives you this value in its dashboard (Sending → Domains → your domain → DKIM). Paste it exactly.".to_string(),
            purpose: "DKIM: a signature that proves the mail really came from your domain.",
        }),
        "brevo" => records.push(DnsRecord {
            record_type: "TXT",
            host: "mail._domainkey".to_string(),
            value: "Brevo gives you this value in its dashboard (Senders & IP → Domains → your domain). Paste it exactly.".to_string(),
            purpose: "DKIM: a signature that proves the mail really came from your domain.",
        }),
        "postmark" => records.push(DnsRecord {
            record_type: "TXT",
            host: "pm._domainkey".to_string(),
            value: "Postmark gives you this value in its dashboard (Sender Signatures → your domain → DKIM). Paste it exactly.".to_string(),
            purpose: "DKIM: a signature that proves the mail really came from your domain.",
        }),
        "cloudflare" => records.push(DnsRecord {
            record_type: "TXT",
            host: "cf._domainkey".to_string(),
            value: "Cloudflare Email Sending creates the DKIM record for you when the domain is on Cloudflare DNS — check Email → Email Sending in the Cloudflare dashboard.".to_string(),
            purpose: "DKIM: a signature that proves the mail really came from your domain.",
        }),
        _ => {}
    }
    DnsGuidance {
        domain,
        records,
        verified: dns_verified,
        note: if dns_verified {
            "You confirmed these records are in place. Wordless does not verify DNS live yet — if mail starts landing in spam, re-check the records at your registrar.".to_string()
        } else {
            "Your from-domain is NOT verified. Mail sent from an unverified domain is far more likely to land in spam. Add the records above at your registrar, then press “I added these records”. Wordless does not check DNS live yet — this is your confirmation, not a live verification.".to_string()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guidance_names_spf_include_per_provider() {
        let mut s = MailSettings::default();
        s.provider = "resend".to_string();
        s.from_email = "hello@acme.example".to_string();
        let g = dns_guidance(&s, false);
        assert_eq!(g.domain, "acme.example");
        assert!(g.records.iter().any(|r| r.value.contains("_spf.resend.com")));
        assert!(!g.verified);
        assert!(g.note.contains("NOT verified"));
        let g2 = dns_guidance(&s, true);
        assert!(g2.verified);
    }

    #[test]
    fn no_from_address_means_no_guidance() {
        let s = MailSettings::default();
        let g = dns_guidance(&s, false);
        assert!(g.records.is_empty());
        assert!(g.domain.is_empty());
    }
}

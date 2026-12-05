//! Who voted: the visitor key, and the cookie that carries it.
//!
//! The rules are written out in `lib.rs` (module docs) — this file
//! is the mechanism. Three facts matter for the rest of the code:
//!
//! - `voter_key` is the ONLY value ever stored in
//!   `wl_polls_votes.voter_key`. The raw IP never reaches the
//!   database; the cookie token is random, not derived from anything
//!   personal.
//! - A signed-in account beats a cookie, and a cookie beats an IP
//!   hash — the strongest signal the request carries wins, and the
//!   key is stable for that visitor for that poll.
//! - The IP hash is salted with the poll id (`poll_id:ip`), so the
//!   same address maps to a different key on every poll: votes on
//!   two polls cannot be joined into one trail.

/// The cookie that marks an anonymous voter's browser.
pub const VOTER_COOKIE: &str = "wl_poll_voter";

/// The strongest identity a request carries, in priority order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoterIdentity {
    /// A signed-in account (`user:<id>`).
    Account(i64),
    /// The `wl_poll_voter` cookie token (`cookie:<token>`).
    Cookie(String),
    /// A raw IP address, hashed per poll (`ip:<hash>`).
    Ip(String),
}

/// The stored key for one visitor on one poll.
pub fn voter_key(identity: &VoterIdentity, poll_id: i64) -> String {
    match identity {
        VoterIdentity::Account(id) => format!("user:{id}"),
        VoterIdentity::Cookie(token) => format!("cookie:{token}"),
        VoterIdentity::Ip(ip) => format!("ip:{}", fnv_hex(&format!("{poll_id}:{ip}"))),
    }
}

/// FNV-1a hex — a vote-integrity key only (never a credential, never
/// stored alongside the raw value). Same algorithm as the Forms
/// plugin's rate-limit key (`routes_newplugins.rs`), so the two
/// plugins hash an address the same way.
pub fn fnv_hex(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// A fresh voter token: 16 random bytes as hex. Falls back to
/// time-based hex only when the platform RNG is unavailable (never a
/// panic, never a short token in practice).
pub fn new_voter_token() -> String {
    match wordless_kernel::crypto::random_bytes(16) {
        Ok(b) => b.iter().map(|x| format!("{x:02x}")).collect(),
        Err(_) => format!(
            "{:x}{:x}",
            wordless_kernel::time::now_ms(),
            wordless_kernel::time::now_ms() ^ 0x9e3779b97f4a7c15
        ),
    }
}

/// The `Set-Cookie` value for a fresh voter token: HttpOnly (page
/// JavaScript never needs to read it), SameSite=Lax, one year,
/// site-wide.
pub fn voter_cookie_header(token: &str) -> String {
    format!("{VOTER_COOKIE}={token}; Path=/; Max-Age=31536000; HttpOnly; SameSite=Lax")
}

/// Read one named value out of a `Cookie:` header (`name=value`
/// pairs separated by `;`). Returns `None` when the cookie is
/// absent — the caller then falls back to the IP hash.
pub fn cookie_value(cookie_header: Option<&str>, name: &str) -> Option<String> {
    let header = cookie_header?;
    for part in header.split(';') {
        let part = part.trim();
        if let Some((k, v)) = part.split_once('=') {
            if k.trim() == name {
                let v = v.trim();
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

/// Pick the identity for a request: account first, then the voter
/// cookie, then the IP. `ip` is the request's remote address as the
/// worker saw it (never stored — only its per-poll hash is).
pub fn identity_for_request(
    account_id: Option<i64>,
    cookie_token: Option<String>,
    ip: &str,
) -> VoterIdentity {
    if let Some(id) = account_id {
        return VoterIdentity::Account(id);
    }
    if let Some(token) = cookie_token {
        return VoterIdentity::Cookie(token);
    }
    VoterIdentity::Ip(ip.to_string())
}

/// All of a visitor's keys for one poll, strongest first, plus the
/// primary key the vote is recorded under. The vote check consults
/// every key (`cast_vote` / `load_public_poll`); the vote itself is
/// stored under the primary only. `account_id` is the signed-in
/// user, `cookie_token` the `wl_poll_voter` value, `ip` the remote
/// address (hashed per poll, never stored raw).
pub fn voter_keys(
    account_id: Option<i64>,
    cookie_token: Option<&str>,
    ip: &str,
    poll_id: i64,
) -> (String, Vec<String>) {
    let mut keys: Vec<String> = Vec::new();
    let primary = if let Some(id) = account_id {
        keys.push(voter_key(&VoterIdentity::Account(id), poll_id));
        if let Some(token) = cookie_token {
            keys.push(voter_key(&VoterIdentity::Cookie(token.to_string()), poll_id));
        }
        keys.push(voter_key(&VoterIdentity::Ip(ip.to_string()), poll_id));
        keys[0].clone()
    } else if let Some(token) = cookie_token {
        keys.push(voter_key(&VoterIdentity::Cookie(token.to_string()), poll_id));
        keys.push(voter_key(&VoterIdentity::Ip(ip.to_string()), poll_id));
        keys[0].clone()
    } else {
        keys.push(voter_key(&VoterIdentity::Ip(ip.to_string()), poll_id));
        keys[0].clone()
    };
    (primary, keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_stable_and_distinct_per_signal() {
        let poll = 12;
        assert_eq!(voter_key(&VoterIdentity::Account(7), poll), "user:7");
        assert_eq!(
            voter_key(&VoterIdentity::Cookie("abc".to_string()), poll),
            "cookie:abc"
        );
        let ip_a = voter_key(&VoterIdentity::Ip("197.210.29.4".to_string()), poll);
        assert_eq!(ip_a, voter_key(&VoterIdentity::Ip("197.210.29.4".to_string()), poll));
        assert_ne!(ip_a, voter_key(&VoterIdentity::Ip("197.210.29.5".to_string()), poll));
        // Same IP, different poll: a different key (no cross-poll trail).
        assert_ne!(ip_a, voter_key(&VoterIdentity::Ip("197.210.29.4".to_string()), 13));
        // The raw IP never appears in the key.
        assert!(!ip_a.contains("197.210"));
    }

    #[test]
    fn account_beats_cookie_beats_ip() {
        assert_eq!(
            identity_for_request(Some(7), Some("tok".to_string()), "1.2.3.4"),
            VoterIdentity::Account(7)
        );
        assert_eq!(
            identity_for_request(None, Some("tok".to_string()), "1.2.3.4"),
            VoterIdentity::Cookie("tok".to_string())
        );
        assert_eq!(
            identity_for_request(None, None, "1.2.3.4"),
            VoterIdentity::Ip("1.2.3.4".to_string())
        );
    }

    #[test]
    fn cookie_parsing_reads_the_named_value_only() {
        let header = "session=xyz; wl_poll_voter=deadbeef0123; other=1";
        assert_eq!(
            cookie_value(Some(header), VOTER_COOKIE),
            Some("deadbeef0123".to_string())
        );
        assert_eq!(cookie_value(Some(header), "session"), Some("xyz".to_string()));
        assert_eq!(cookie_value(Some(header), "missing"), None);
        assert_eq!(cookie_value(None, VOTER_COOKIE), None);
        assert_eq!(cookie_value(Some("wl_poll_voter=;"), VOTER_COOKIE), None);
    }

    #[test]
    fn voter_keys_list_strongest_first_and_cover_all_signals() {
        let (primary, keys) = voter_keys(Some(7), Some("tok"), "1.2.3.4", 12);
        assert_eq!(primary, "user:7");
        assert_eq!(keys.len(), 3);
        assert!(keys[0].starts_with("user:"));
        assert!(keys[1].starts_with("cookie:"));
        assert!(keys[2].starts_with("ip:"));
        let (primary, keys) = voter_keys(None, Some("tok"), "1.2.3.4", 12);
        assert_eq!(primary, "cookie:tok");
        assert_eq!(keys.len(), 2);
        let (primary, keys) = voter_keys(None, None, "1.2.3.4", 12);
        assert!(primary.starts_with("ip:"));
        assert_eq!(keys.len(), 1);
    }

    #[test]
    fn tokens_are_unique_hex_and_the_cookie_is_http_only() {
        let a = new_voter_token();
        let b = new_voter_token();
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        let header = voter_cookie_header(&a);
        assert!(header.starts_with("wl_poll_voter="));
        assert!(header.contains("HttpOnly"));
        assert!(header.contains("SameSite=Lax"));
    }
}

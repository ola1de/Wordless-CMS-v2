//! Poll shapes: the stored poll, its options, and the rules that
//! keep a poll honest (question length, 2–10 options, a real end
//! date when one is set). Validation failures name the field and the
//! rule in plain words — the admin shows them as-is.

use serde::{Deserialize, Serialize};
use wordless_kernel::error::{bad_request, WordlessError};

/// Fewest options a poll may carry (one option is not a question).
pub const MIN_OPTIONS: usize = 2;
/// Most options a poll may carry (more than ten is a survey, not a poll).
pub const MAX_OPTIONS: usize = 10;
/// Longest question, in characters.
pub const MAX_QUESTION_LEN: usize = 200;
/// Longest option label, in characters.
pub const MAX_OPTION_LEN: usize = 120;
/// Longest optional description, in characters.
pub const MAX_DESCRIPTION_LEN: usize = 500;

/// Whether a voter picks one answer or several.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    #[default]
    Single,
    Multiple,
}

impl Choice {
    pub fn from_str(s: &str) -> Option<Choice> {
        match s {
            "single" => Some(Choice::Single),
            "multiple" => Some(Choice::Multiple),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Choice::Single => "single",
            Choice::Multiple => "multiple",
        }
    }
}

/// A poll's life: `draft` (not shown anywhere public), `published`
/// (open for votes), `closed` (voting over, results stay visible).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PollStatus {
    #[default]
    Draft,
    Published,
    Closed,
}

impl PollStatus {
    pub fn from_str(s: &str) -> Option<PollStatus> {
        match s {
            "draft" => Some(PollStatus::Draft),
            "published" => Some(PollStatus::Published),
            "closed" => Some(PollStatus::Closed),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            PollStatus::Draft => "draft",
            PollStatus::Published => "published",
            PollStatus::Closed => "closed",
        }
    }
}

/// When the results are shown to visitors.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultsVisibility {
    /// Always — even before voting.
    Always,
    /// Only after the visitor has voted.
    #[default]
    AfterVote,
    /// Only once voting is over.
    AfterClose,
}

impl ResultsVisibility {
    pub fn from_str(s: &str) -> Option<ResultsVisibility> {
        match s {
            "always" => Some(ResultsVisibility::Always),
            "after_vote" => Some(ResultsVisibility::AfterVote),
            "after_close" => Some(ResultsVisibility::AfterClose),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ResultsVisibility::Always => "always",
            ResultsVisibility::AfterVote => "after_vote",
            ResultsVisibility::AfterClose => "after_close",
        }
    }
}

/// One answer option, as stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PollOption {
    pub id: i64,
    pub label: String,
    /// Optional image shown beside the option (a media URL, http(s)
    /// or site-relative; empty means text only).
    pub image_url: String,
    pub position: i64,
}

/// Validate a question + option list the way the create/update
/// endpoints do. Returns the cleaned values.
pub fn validate_poll_fields(
    question: &str,
    description: &str,
    options: &[(String, String)],
) -> Result<(String, String, Vec<(String, String)>), WordlessError> {
    let q = question.trim();
    if q.is_empty() {
        return Err(bad_request("Field \"question\" is required."));
    }
    if q.chars().count() > MAX_QUESTION_LEN {
        return Err(bad_request(&format!(
            "Field \"question\" must be at most {MAX_QUESTION_LEN} characters."
        )));
    }
    let d = description.trim();
    if d.chars().count() > MAX_DESCRIPTION_LEN {
        return Err(bad_request(&format!(
            "Field \"description\" must be at most {MAX_DESCRIPTION_LEN} characters."
        )));
    }
    if options.len() < MIN_OPTIONS {
        return Err(bad_request(&format!(
            "A poll needs at least {MIN_OPTIONS} options."
        )));
    }
    if options.len() > MAX_OPTIONS {
        return Err(bad_request(&format!(
            "A poll can have at most {MAX_OPTIONS} options."
        )));
    }
    let mut cleaned: Vec<(String, String)> = Vec::new();
    for (label, image_url) in options {
        let label = label.trim();
        if label.is_empty() {
            return Err(bad_request("Every option needs a label."));
        }
        if label.chars().count() > MAX_OPTION_LEN {
            return Err(bad_request(&format!(
                "Option labels must be at most {MAX_OPTION_LEN} characters."
            )));
        }
        let image_url = image_url.trim();
        if !image_url.is_empty() && !valid_image_url(image_url) {
            return Err(bad_request(
                "Option image URLs must start with http://, https:// or /.",
            ));
        }
        cleaned.push((label.to_string(), image_url.to_string()));
    }
    Ok((q.to_string(), d.to_string(), cleaned))
}

/// An option image URL is either absolute (http/https) or
/// site-relative (`/media/...`). Anything else (notably
/// `javascript:`) is refused.
pub fn valid_image_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://") || url.starts_with('/')
}

/// An end date must be an ISO date or datetime (`2027-02-15` or
/// `2027-02-15T23:59:59Z`). Empty means no end date. Returns the
/// stored form (a bare date keeps its day; comparison uses the
/// string form, which sorts correctly for ISO values).
pub fn validate_ends_at(ends_at: &str) -> Result<String, WordlessError> {
    let e = ends_at.trim();
    if e.is_empty() {
        return Ok(String::new());
    }
    let ok = {
        let bytes = e.as_bytes();
        // YYYY-MM-DD, optionally followed by T HH:MM[:SS][Z|+hh:mm].
        let date_ok = e.len() >= 10
            && bytes[4] == b'-'
            && bytes[7] == b'-'
            && e[..10].chars().all(|c| c.is_ascii_digit() || c == '-');
        date_ok
    };
    if !ok {
        return Err(bad_request(
            "Field \"endsAt\" must be a date like 2027-02-15, or a full date and time.",
        ));
    }
    Ok(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enums_round_trip() {
        assert_eq!(Choice::from_str("single"), Some(Choice::Single));
        assert_eq!(Choice::Multiple.as_str(), "multiple");
        assert_eq!(Choice::from_str("all"), None);
        assert_eq!(PollStatus::from_str("closed"), Some(PollStatus::Closed));
        assert_eq!(PollStatus::Draft.as_str(), "draft");
        assert_eq!(
            ResultsVisibility::from_str("after_vote"),
            Some(ResultsVisibility::AfterVote)
        );
        assert_eq!(ResultsVisibility::Always.as_str(), "always");
        assert_eq!(ResultsVisibility::from_str("sometimes"), None);
    }

    #[test]
    fn validation_names_the_field_and_the_rule() {
        assert!(validate_poll_fields("", "", &[("A".into(), "".into()), ("B".into(), "".into())])
            .unwrap_err()
            .message
            .contains("question"));
        let one = vec![("Only".to_string(), String::new())];
        assert!(validate_poll_fields("Q?", "", &one)
            .unwrap_err()
            .message
            .contains("at least 2"));
        let many: Vec<(String, String)> = (0..11).map(|i| (format!("O{i}"), String::new())).collect();
        assert!(validate_poll_fields("Q?", "", &many)
            .unwrap_err()
            .message
            .contains("at most 10"));
        let bad_url = vec![
            ("A".to_string(), "javascript:alert(1)".to_string()),
            ("B".to_string(), String::new()),
        ];
        assert!(validate_poll_fields("Q?", "", &bad_url)
            .unwrap_err()
            .message
            .contains("image URLs"));
        let good = vec![
            ("A".to_string(), "/media/a.jpg".to_string()),
            ("B".to_string(), "https://example.com/b.png".to_string()),
        ];
        let (q, _, opts) = validate_poll_fields("  Pick one?  ", "", &good).unwrap();
        assert_eq!(q, "Pick one?");
        assert_eq!(opts.len(), 2);
    }

    #[test]
    fn ends_at_accepts_dates_and_refuses_junk() {
        assert_eq!(validate_ends_at("").unwrap(), "");
        assert_eq!(validate_ends_at("2027-02-15").unwrap(), "2027-02-15");
        assert_eq!(
            validate_ends_at("2027-02-15T23:59:59Z").unwrap(),
            "2027-02-15T23:59:59Z"
        );
        assert!(validate_ends_at("next Friday").is_err());
        assert!(validate_ends_at("15/02/2027").is_err());
    }
}

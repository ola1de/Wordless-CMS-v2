//! Results maths: counts and percentages, and the CSV export.
//!
//! Percentages are per option against total *ballots* (distinct
//! voters), not against total selections. On a single-choice poll
//! the two are the same and the percentages add up to 100. On a
//! multiple-choice poll a voter picks several answers, so the
//! percentages can add up to more than 100 — that is correct, and
//! the results view says so in plain words ("voters could pick more
//! than one").
//!
//! Percentages are rounded to one decimal place. Rounding can leave
//! a single-choice poll showing 99.9 or 100.1 in total; the counts
//! are always exact, and the percentages are labelled as rounded.

use serde::{Deserialize, Serialize};

/// One option's result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionResult {
    pub option_id: i64,
    pub label: String,
    pub image_url: String,
    pub votes: i64,
    /// Percentage of ballots that picked this option, one decimal.
    pub percentage: f64,
}

/// A poll's results: per-option counts plus the ballot total.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PollResults {
    pub options: Vec<OptionResult>,
    /// Distinct voters (ballots). For a multiple-choice poll this is
    /// smaller than the sum of `votes`.
    pub total_ballots: i64,
    /// Every selection made (sum of `votes`).
    pub total_votes: i64,
}

/// Percentage of `part` out of `total`, rounded to one decimal.
/// Zero total is 0.0, never a division by zero.
pub fn percentage(part: i64, total: i64) -> f64 {
    if total <= 0 || part <= 0 {
        return 0.0;
    }
    ((part as f64 / total as f64) * 1000.0).round() / 10.0
}

/// Build results from option labels and per-option vote counts.
/// `options` is `(id, label, image_url)` in display order;
/// `counts` maps option id → votes; `total_ballots` is the distinct
/// voter count (the caller counts it from `wl_polls_votes`).
pub fn compute_results(
    options: &[(i64, String, String)],
    counts: &[(i64, i64)],
    total_ballots: i64,
) -> PollResults {
    let mut total_votes: i64 = 0;
    let results: Vec<OptionResult> = options
        .iter()
        .map(|(id, label, image_url)| {
            let votes = counts
                .iter()
                .find(|(oid, _)| oid == id)
                .map(|(_, c)| *c)
                .unwrap_or(0);
            total_votes += votes;
            OptionResult {
                option_id: *id,
                label: label.clone(),
                image_url: image_url.clone(),
                votes,
                percentage: percentage(votes, total_ballots),
            }
        })
        .collect();
    PollResults {
        options: results,
        total_ballots,
        total_votes,
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// The admin CSV export: one row per option (option, votes,
/// percentage), then a total line with the ballot count. The ballot
/// count is the honest denominator for a multiple-choice poll, so
/// it is printed, not implied.
pub fn results_csv(question: &str, results: &PollResults, multiple: bool) -> String {
    let mut csv = String::new();
    csv.push_str(&format!("Poll,{}\n", csv_escape(question)));
    csv.push_str("option,votes,percentage\n");
    for o in &results.options {
        csv.push_str(&format!(
            "{},{},{}\n",
            csv_escape(&o.label),
            o.votes,
            format!("{:.1}", o.percentage)
        ));
    }
    csv.push_str(&format!(
        "Total ballots,{}{}\n",
        results.total_ballots,
        if multiple { " (voters could pick more than one)" } else { "" }
    ));
    csv
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts() -> Vec<(i64, String, String)> {
        vec![
            (1, "Tea".to_string(), String::new()),
            (2, "Coffee".to_string(), String::new()),
            (3, "Zobo".to_string(), String::new()),
        ]
    }

    #[test]
    fn single_choice_percentages_add_up() {
        let r = compute_results(&opts(), &[(1, 3), (2, 6), (3, 1)], 10);
        assert_eq!(r.total_ballots, 10);
        assert_eq!(r.total_votes, 10);
        assert_eq!(r.options[0].percentage, 30.0);
        assert_eq!(r.options[1].percentage, 60.0);
        assert_eq!(r.options[2].percentage, 10.0);
    }

    #[test]
    fn multiple_choice_percentages_can_pass_100() {
        // 4 voters, 7 selections: tea 3/4, coffee 3/4, zobo 1/4.
        let r = compute_results(&opts(), &[(1, 3), (2, 3), (3, 1)], 4);
        assert_eq!(r.total_ballots, 4);
        assert_eq!(r.total_votes, 7);
        assert_eq!(r.options[0].percentage, 75.0);
        assert_eq!(r.options[1].percentage, 75.0);
        assert_eq!(r.options[2].percentage, 25.0);
    }

    #[test]
    fn zero_votes_is_zero_not_nan() {
        let r = compute_results(&opts(), &[], 0);
        assert!(r.options.iter().all(|o| o.votes == 0 && o.percentage == 0.0));
        assert_eq!(r.total_ballots, 0);
    }

    #[test]
    fn percentages_round_to_one_decimal() {
        // 1 of 3 ballots: 33.333… → 33.3.
        assert_eq!(percentage(1, 3), 33.3);
        assert_eq!(percentage(2, 3), 66.7);
        assert_eq!(percentage(0, 5), 0.0);
        assert_eq!(percentage(5, 0), 0.0);
    }

    #[test]
    fn csv_quotes_labels_and_prints_ballots() {
        let r = compute_results(&opts(), &[(1, 3), (2, 6), (3, 1)], 10);
        let csv = results_csv("Tea, or coffee?", &r, false);
        assert!(csv.starts_with("Poll,\"Tea, or coffee?\"\n"));
        assert!(csv.contains("option,votes,percentage\n"));
        assert!(csv.contains("Coffee,6,60.0\n"));
        assert!(csv.contains("Total ballots,10\n"));
        let csv_multi = results_csv("Pick any", &r, true);
        assert!(csv_multi.contains("voters could pick more than one"));
    }
}

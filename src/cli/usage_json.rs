//! Shape of `daily`, `weekly` and `monthly --json`.
//!
//! Kept apart from [`DailySummary`] because that type is also the on-disk cache
//! format: what only the output needs must not end up in the cache.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use serde::Serialize;

use crate::types::{DailySummary, ModelUsage, Result, ToktrackError};

#[derive(Serialize)]
struct PeriodJson<'a> {
    date: NaiveDate,
    total_input_tokens: u64,
    total_output_tokens: u64,
    total_cache_read_tokens: u64,
    total_cache_creation_tokens: u64,
    total_reasoning_tokens: u64,
    total_cache_creation_5m_tokens: u64,
    total_cache_creation_1h_tokens: u64,
    total_web_search_requests: u64,
    total_cost_usd: f64,
    models: HashMap<&'a str, ModelJson<'a>>,
}

#[derive(Serialize)]
struct ModelJson<'a> {
    #[serde(flatten)]
    usage: &'a ModelUsage,
    /// Some of this usage has no cost counted, so `cost_usd` may be too low.
    has_unpriced_usage: bool,
}

impl<'a> PeriodJson<'a> {
    fn new(period: &'a DailySummary, unpriced: &HashSet<(NaiveDate, &str)>) -> Self {
        // Destructured without `..` so a new field has to be handled here.
        let DailySummary {
            date,
            total_input_tokens,
            total_output_tokens,
            total_cache_read_tokens,
            total_cache_creation_tokens,
            total_reasoning_tokens,
            total_cache_creation_5m_tokens,
            total_cache_creation_1h_tokens,
            total_web_search_requests,
            total_cost_usd,
            models,
            // Keyed by raw working directories, which often include the OS
            // username. They stay in the local cache and the TUI.
            projects: _,
        } = period;

        Self {
            date: *date,
            total_input_tokens: *total_input_tokens,
            total_output_tokens: *total_output_tokens,
            total_cache_read_tokens: *total_cache_read_tokens,
            total_cache_creation_tokens: *total_cache_creation_tokens,
            total_reasoning_tokens: *total_reasoning_tokens,
            total_cache_creation_5m_tokens: *total_cache_creation_5m_tokens,
            total_cache_creation_1h_tokens: *total_cache_creation_1h_tokens,
            total_web_search_requests: *total_web_search_requests,
            total_cost_usd: *total_cost_usd,
            models: models
                .iter()
                .map(|(name, usage)| {
                    let has_unpriced_usage = unpriced.contains(&(*date, name.as_str()));
                    (
                        name.as_str(),
                        ModelJson {
                            usage,
                            has_unpriced_usage,
                        },
                    )
                })
                .collect(),
        }
    }
}

/// Render `periods` as JSON, newest first.
///
/// `source_days` are the same days before sources and dates were summed, and
/// `period_start` maps a day to the date of its period. Once a day without a
/// price is added to a day with one, the sum is no longer $0 and hides the gap.
pub(super) fn render<'a>(
    mut periods: Vec<DailySummary>,
    source_days: impl IntoIterator<Item = &'a DailySummary>,
    period_start: impl Fn(NaiveDate) -> NaiveDate,
) -> Result<String> {
    let unpriced: HashSet<(NaiveDate, &str)> = source_days
        .into_iter()
        .flat_map(|day| {
            let period = period_start(day.date);
            day.models
                .iter()
                .filter(|(_, usage)| usage.is_unpriced())
                .map(move |(name, _)| (period, name.as_str()))
        })
        .collect();

    periods.sort_by_key(|period| std::cmp::Reverse(period.date));
    let output: Vec<PeriodJson> = periods
        .iter()
        .map(|period| PeriodJson::new(period, &unpriced))
        .collect();
    serde_json::to_string_pretty(&output).map_err(|e| ToktrackError::Parse(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::Aggregator;
    use crate::types::ProjectUsage;
    use serde_json::{json, Value};

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn day(date: NaiveDate, models: &[(&str, u64, f64)]) -> DailySummary {
        DailySummary {
            date,
            total_input_tokens: models.iter().map(|m| m.1).sum(),
            total_output_tokens: 0,
            total_cache_read_tokens: 0,
            total_cache_creation_tokens: 0,
            total_reasoning_tokens: 0,
            total_cache_creation_5m_tokens: 0,
            total_cache_creation_1h_tokens: 0,
            total_web_search_requests: 0,
            total_cost_usd: models.iter().map(|m| m.2).sum(),
            models: models
                .iter()
                .map(|(name, tokens, cost)| {
                    let usage = ModelUsage {
                        input_tokens: *tokens,
                        cost_usd: *cost,
                        count: 1,
                        ..Default::default()
                    };
                    (name.to_string(), usage)
                })
                .collect(),
            projects: HashMap::new(),
        }
    }

    fn daily_json(days: &[DailySummary]) -> Value {
        let merged = Aggregator::merge_by_date(days.to_vec());
        serde_json::from_str(&render(merged, days, |date| date).unwrap()).unwrap()
    }

    fn flag(period: &Value, model: &str) -> bool {
        period["models"][model]["has_unpriced_usage"]
            .as_bool()
            .unwrap()
    }

    #[test]
    fn marks_only_models_whose_tokens_have_no_cost() {
        let json = daily_json(&[day(
            date(2026, 12, 1),
            &[
                ("priced", 10, 0.5),
                ("unknown", 10, 0.0),
                ("unused", 0, 0.0),
            ],
        )]);

        assert!(!flag(&json[0], "priced"));
        assert!(flag(&json[0], "unknown"));
        assert!(!flag(&json[0], "unused"));
    }

    #[test]
    fn keeps_the_mark_when_another_source_priced_the_model_that_day() {
        let today = date(2026, 12, 1);
        let json = daily_json(&[
            day(today, &[("shared", 10, 0.0)]),
            day(today, &[("shared", 10, 0.5)]),
        ]);

        assert_eq!(json[0]["models"]["shared"]["cost_usd"], 0.5);
        assert!(flag(&json[0], "shared"));
    }

    #[test]
    fn weeks_and_months_keep_the_mark_of_their_own_days() {
        // Saturday Nov 28 and Sunday Nov 29 fall in different weeks, Nov 30 and
        // Dec 1 in different months.
        let days = [
            day(date(2026, 11, 28), &[("model", 10, 0.5)]),
            day(date(2026, 11, 29), &[("model", 10, 0.0)]),
            day(date(2026, 11, 30), &[("model", 10, 0.5)]),
            day(date(2026, 12, 1), &[("model", 10, 0.5)]),
        ];

        let weekly = render(Aggregator::weekly(&days), &days, Aggregator::week_start).unwrap();
        let weekly: Value = serde_json::from_str(&weekly).unwrap();
        assert_eq!(weekly[0]["date"], "2026-11-29");
        assert_eq!(weekly[0]["models"]["model"]["cost_usd"], 1.0);
        assert!(flag(&weekly[0], "model"));
        assert!(!flag(&weekly[1], "model"));

        let monthly = render(Aggregator::monthly(&days), &days, Aggregator::month_start).unwrap();
        let monthly: Value = serde_json::from_str(&monthly).unwrap();
        assert_eq!(monthly[0]["date"], "2026-12-01");
        assert!(!flag(&monthly[0], "model"));
        assert!(flag(&monthly[1], "model"));
    }

    #[test]
    fn adds_one_model_field_and_leaves_the_rest_as_cached() {
        let summary = day(date(2026, 12, 1), &[("unknown", 10, 0.0)]);
        let mut expected = json!([&summary]);
        expected[0]["models"]["unknown"]["has_unpriced_usage"] = json!(true);

        assert_eq!(daily_json(std::slice::from_ref(&summary)), expected);
        assert!(!serde_json::to_string(&summary)
            .unwrap()
            .contains("has_unpriced_usage"));
    }

    #[test]
    fn lists_newest_first() {
        let json = daily_json(&[
            day(date(2026, 12, 1), &[("model", 10, 0.5)]),
            day(date(2026, 12, 2), &[("model", 10, 0.5)]),
        ]);

        assert_eq!(json[0]["date"], "2026-12-02");
        assert_eq!(json[1]["date"], "2026-12-01");
    }

    #[test]
    fn leaves_out_project_paths() {
        let mut summary = day(date(2026, 1, 1), &[("model", 100, 1.0)]);
        summary.projects.insert(
            "/work/secret-dir".to_string(),
            ProjectUsage {
                input_tokens: 100,
                ..Default::default()
            },
        );

        let json = render(vec![summary.clone()], [&summary], |date| date).unwrap();
        assert!(!json.contains("projects"), "projects key leaked: {json}");
        assert!(!json.contains("secret-dir"), "raw path leaked: {json}");
    }
}

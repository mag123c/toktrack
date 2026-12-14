use std::collections::HashMap;

use chrono::{Datelike, NaiveDate};

use crate::types::{DailySummary, ModelUsage};

#[derive(Default)]
struct CostDay<'a> {
    tokens: u64,
    cost: f64,
    models: HashMap<&'a str, (u64, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecapSummary {
    pub year: i32,
    pub tokens: u64,
    pub cost_usd: Option<f64>,
    pub partial: bool,
}

impl RecapSummary {
    pub fn from_sources(
        sources: &HashMap<String, Vec<DailySummary>>,
        today: NaiveDate,
    ) -> Option<Self> {
        let mut by_date: HashMap<NaiveDate, CostDay<'_>> = HashMap::new();

        for (source, days) in sources {
            if !is_local_source(source) {
                continue;
            }
            for day in days {
                if day.date.year() != today.year() || day.date > today {
                    continue;
                }
                let aggregate = by_date.entry(day.date).or_default();
                aggregate.cost += day.total_cost_usd;
                aggregate.tokens = aggregate.tokens.saturating_add(token_total(day));
                for (name, model) in &day.models {
                    let entry = aggregate.models.entry(name.as_str()).or_default();
                    entry.0 = entry.0.saturating_add(model_tokens(model));
                    entry.1 += model.cost_usd;
                }
            }
        }

        let mut tokens = 0_u64;
        let mut cost = 0.0;
        let mut partial = false;
        for day in by_date.values() {
            tokens = tokens.saturating_add(day.tokens);
            cost += day.cost;
            if day.tokens > 0 && has_unpriced_usage(day.cost, day.models.values().copied()) {
                partial = true;
            }
        }

        (tokens > 0).then(|| Self {
            year: today.year(),
            tokens,
            cost_usd: (cost > 0.0 && cost.is_finite()).then_some(cost),
            partial,
        })
    }

    pub fn tokens_label(&self) -> String {
        let scale = if self.tokens >= 1_000_000_000_000 {
            Some((1_000_000_000_000_u128, "T"))
        } else if self.tokens >= 1_000_000_000 {
            Some((1_000_000_000_u128, "B"))
        } else if self.tokens >= 1_000_000 {
            Some((1_000_000_u128, "M"))
        } else if self.tokens >= 10_000 {
            Some((1_000_u128, "K"))
        } else {
            None
        };
        if let Some((scale, suffix)) = scale {
            let hundredths = ((self.tokens as u128 * 100) + scale / 2) / scale;
            let whole = hundredths / 100;
            let fraction = hundredths % 100;
            if fraction == 0 {
                format!("{whole}{suffix}")
            } else if fraction.is_multiple_of(10) {
                format!("{whole}.{}{suffix}", fraction / 10)
            } else {
                format!("{whole}.{fraction:02}{suffix}")
            }
        } else {
            comma_group(self.tokens)
        }
    }

    pub fn cost_label(&self) -> Option<String> {
        let cost = self
            .cost_usd
            .filter(|value| *value > 0.0 && value.is_finite())?;
        if cost < 0.01 {
            return Some("<$0.01".into());
        }
        let amount = if cost >= 1_000_000.0 {
            format!("{:.2}M", cost / 1_000_000.0)
        } else if cost >= 100_000.0 {
            format!("{}K", (cost / 1_000.0).round() as u64)
        } else if cost >= 1_000.0 {
            format!("{:.2}K", cost / 1_000.0)
        } else {
            let cents = (cost * 100.0).round() as u64;
            format!("{}.{:02}", comma_group(cents / 100), cents % 100)
        };
        let amount = if amount.ends_with(".00M") || amount.ends_with(".00K") {
            amount.replace(".00", "")
        } else {
            amount
        };
        Some(format!("~${amount}"))
    }
}

pub(crate) fn token_total(day: &DailySummary) -> u64 {
    day.total_input_tokens
        .saturating_add(day.total_output_tokens)
        .saturating_add(day.total_cache_read_tokens)
        .saturating_add(day.total_cache_creation_tokens)
        .saturating_add(day.total_reasoning_tokens)
}

pub(crate) fn has_unpriced_usage(
    day_cost: f64,
    mut models: impl Iterator<Item = (u64, f64)>,
) -> bool {
    day_cost == 0.0 || models.any(|(tokens, cost)| tokens > 0 && cost == 0.0)
}

pub(crate) fn model_tokens(model: &ModelUsage) -> u64 {
    model
        .input_tokens
        .saturating_add(model.output_tokens)
        .saturating_add(model.cache_read_tokens)
        .saturating_add(model.cache_creation_tokens)
        .saturating_add(model.reasoning_tokens)
}

pub(crate) fn is_local_source(source: &str) -> bool {
    matches!(
        source,
        "claude-code"
            | "copilot"
            | "codex"
            | "gemini"
            | "qwen"
            | "opencode"
            | "pi-agent"
            | "antigravity"
            | "grok"
            | "cline"
    )
}

fn comma_group(value: u64) -> String {
    let text = value.to_string();
    let mut out = String::with_capacity(text.len() + text.len() / 3);
    for (index, digit) in text.chars().enumerate() {
        if index > 0 && (text.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ModelUsage;

    fn day(date: (i32, u32, u32), tokens: [u64; 5], cost: f64, model_cost: f64) -> DailySummary {
        let [input, output, cache_read, cache_creation, reasoning] = tokens;
        DailySummary {
            date: NaiveDate::from_ymd_opt(date.0, date.1, date.2).unwrap(),
            total_input_tokens: input,
            total_output_tokens: output,
            total_cache_read_tokens: cache_read,
            total_cache_creation_tokens: cache_creation,
            total_reasoning_tokens: reasoning,
            total_cache_creation_5m_tokens: 0,
            total_cache_creation_1h_tokens: 0,
            total_web_search_requests: 0,
            total_cost_usd: cost,
            models: HashMap::from([(
                "gpt-5".into(),
                ModelUsage {
                    input_tokens: input,
                    output_tokens: output,
                    cache_read_tokens: cache_read,
                    cache_creation_tokens: cache_creation,
                    reasoning_tokens: reasoning,
                    cost_usd: model_cost,
                    ..Default::default()
                },
            )]),
            projects: HashMap::new(),
        }
    }

    #[test]
    fn current_year_counts_local_categories_and_excludes_remote_and_future() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let sources = HashMap::from([
            (
                "codex".into(),
                vec![
                    day((2025, 12, 31), [100, 0, 0, 0, 0], 20.0, 20.0),
                    day((2026, 1, 1), [1, 2, 3, 4, 5], 0.2, 0.2),
                    day((2026, 12, 15), [100, 0, 0, 0, 0], 20.0, 20.0),
                ],
            ),
            (
                "codex@devbox".into(),
                vec![day((2026, 1, 1), [1000, 0, 0, 0, 0], 40.0, 40.0)],
            ),
            (
                "antigravity".into(),
                vec![day((2026, 12, 14), [10, 0, 0, 0, 0], 0.3, 0.3)],
            ),
        ]);

        assert_eq!(
            RecapSummary::from_sources(&sources, today),
            Some(RecapSummary {
                year: 2026,
                tokens: 25,
                cost_usd: Some(0.5),
                partial: false,
            })
        );
    }

    #[test]
    fn missing_current_local_usage_returns_none() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let sources = HashMap::from([
            (
                "codex".into(),
                vec![day((2025, 12, 31), [10, 0, 0, 0, 0], 1.0, 1.0)],
            ),
            (
                "codex@devbox".into(),
                vec![day((2026, 12, 14), [10, 0, 0, 0, 0], 1.0, 1.0)],
            ),
        ]);

        assert_eq!(RecapSummary::from_sources(&sources, today), None);
    }

    #[test]
    fn cost_is_partial_when_token_usage_has_unpriced_day_or_model() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let sources = HashMap::from([(
            "codex".into(),
            vec![
                day((2026, 1, 1), [5, 0, 0, 0, 0], 0.2, 0.2),
                day((2026, 1, 2), [7, 0, 0, 0, 0], 0.0, 0.0),
                day((2026, 1, 3), [3, 0, 0, 0, 0], 0.1, 0.0),
            ],
        )]);

        let summary = RecapSummary::from_sources(&sources, today).unwrap();
        assert_eq!(summary.tokens, 15);
        assert!((summary.cost_usd.unwrap() - 0.3).abs() < 1e-9);
        assert!(summary.partial);
        assert_eq!(summary.cost_label().as_deref(), Some("~$0.30"));
    }

    #[test]
    fn coverage_matches_export_when_sources_share_a_date_and_model() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let sources = HashMap::from([
            (
                "codex".into(),
                vec![day((2026, 1, 1), [5, 0, 0, 0, 0], 0.0, 0.0)],
            ),
            (
                "antigravity".into(),
                vec![day((2026, 1, 1), [7, 0, 0, 0, 0], 0.3, 0.3)],
            ),
        ]);

        assert_eq!(
            RecapSummary::from_sources(&sources, today),
            Some(RecapSummary {
                year: 2026,
                tokens: 12,
                cost_usd: Some(0.3),
                partial: false,
            })
        );
    }

    #[test]
    fn separate_unpriced_model_keeps_same_date_coverage_partial() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let mut unpriced = day((2026, 1, 1), [5, 0, 0, 0, 0], 0.0, 0.0);
        let model = unpriced.models.remove("gpt-5").unwrap();
        unpriced.models.insert("unknown".into(), model);
        let sources = HashMap::from([
            ("codex".into(), vec![unpriced]),
            (
                "antigravity".into(),
                vec![day((2026, 1, 1), [7, 0, 0, 0, 0], 0.3, 0.3)],
            ),
        ]);

        assert!(RecapSummary::from_sources(&sources, today).unwrap().partial);
    }

    #[test]
    fn cost_only_day_contributes_to_estimate_but_not_tokens() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let sources = HashMap::from([(
            "codex".into(),
            vec![
                day((2026, 1, 1), [5, 0, 0, 0, 0], 0.1, 0.1),
                day((2026, 1, 2), [0, 0, 0, 0, 0], 0.25, 0.0),
            ],
        )]);

        let summary = RecapSummary::from_sources(&sources, today).unwrap();
        assert_eq!(summary.tokens, 5);
        assert!((summary.cost_usd.unwrap() - 0.35).abs() < 1e-9);
        assert!(!summary.partial);
    }

    #[test]
    fn no_priced_usage_hides_cost() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let sources = HashMap::from([(
            "codex".into(),
            vec![day((2026, 1, 1), [5, 0, 0, 0, 0], 0.0, 0.0)],
        )]);

        let summary = RecapSummary::from_sources(&sources, today).unwrap();
        assert_eq!(summary.cost_usd, None);
        assert_eq!(summary.cost_label(), None);
    }

    #[test]
    fn labels_match_video_number_boundaries() {
        let mut summary = RecapSummary {
            year: 2026,
            tokens: 9_999,
            cost_usd: Some(0.005),
            partial: false,
        };
        assert_eq!(summary.tokens_label(), "9,999");
        assert_eq!(summary.cost_label().as_deref(), Some("<$0.01"));
        for (tokens, label) in [
            (10_000, "10K"),
            (10_500, "10.5K"),
            (1_000_000, "1M"),
            (177_720_000_000, "177.72B"),
            (1_000_000_000_000, "1T"),
        ] {
            summary.tokens = tokens;
            assert_eq!(summary.tokens_label(), label);
        }
        for (cost, label) in [
            (999.99, "~$999.99"),
            (1_250.0, "~$1.25K"),
            (104_400.0, "~$104K"),
            (1_250_000.0, "~$1.25M"),
        ] {
            summary.cost_usd = Some(cost);
            assert_eq!(summary.cost_label().as_deref(), Some(label));
        }
    }

    #[test]
    fn token_sum_saturates_on_extreme_cache_values() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let sources = HashMap::from([(
            "codex".into(),
            vec![
                day((2026, 1, 1), [u64::MAX, 1, 0, 0, 0], 0.2, 0.2),
                day((2026, 1, 2), [1, 0, 0, 0, 0], 0.2, 0.2),
            ],
        )]);

        assert_eq!(
            RecapSummary::from_sources(&sources, today).unwrap().tokens,
            u64::MAX
        );
    }
}

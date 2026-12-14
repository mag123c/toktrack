use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use chrono::{Datelike, Local, NaiveDate};
use serde::Serialize;

use crate::services::data_loader::LoadResult;
use crate::services::recap::{day_has_unpriced_usage, is_local_source, model_tokens, token_total};
use crate::services::{display_name, normalize_model_name, DataLoaderService, RemoteOptions};
use crate::types::{Result, ToktrackError};

#[derive(Debug, Serialize)]
struct RecapDay {
    date: NaiveDate,
    tokens: u64,
}

#[derive(Debug, Serialize)]
struct RecapTool {
    id: String,
    tokens: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum CostCoverage {
    // A positive aggregate estimate cannot prove that every underlying entry was priced.
    Unknown,
    Partial,
    Unavailable,
}

#[derive(Debug, Serialize)]
struct RecapData {
    year: i32,
    end: NaiveDate,
    days: Vec<RecapDay>,
    tools: Vec<RecapTool>,
    model: Option<String>,
    cost_usd: Option<f64>,
    cost_coverage: CostCoverage,
}

fn safe_model_name(key: &str) -> Option<String> {
    let model = key.split("::").next()?;
    let model = normalize_model_name(model);
    if model.len() > 48 || !model.is_ascii() {
        return None;
    }
    let mut parts = model.split('-');
    let family = parts.next()?;
    let rest: Vec<&str> = parts.collect();
    let known_family = matches!(family, "claude" | "gpt" | "gemini" | "grok" | "codex")
        || (family.starts_with('o')
            && family[1..].chars().all(|c| c.is_ascii_digit())
            && family.len() <= 3);
    let known_words = [
        "opus",
        "sonnet",
        "haiku",
        "mini",
        "nano",
        "pro",
        "flash",
        "codex",
        "latest",
        "preview",
        "turbo",
        "fast",
        "max",
        "high",
        "medium",
        "low",
        "thinking",
        "exp",
        "chat",
        "instruct",
        "lite",
        "plus",
        "reasoning",
        "image",
        "live",
        "4o",
        "4o1",
    ];
    if !known_family
        || rest.is_empty() && !family.starts_with('o')
        || !rest.iter().all(|part| {
            !part.is_empty()
                && ((part.len() <= 4 && part.chars().all(|c| c.is_ascii_digit()))
                    || known_words.contains(part)
                    || (part.len() <= 4
                        && part.starts_with(|c: char| c.is_ascii_digit())
                        && part.chars().all(|c| c.is_ascii_alphanumeric())))
        })
    {
        return None;
    }
    Some(display_name(&model))
}

fn build_data(year: i32, end: NaiveDate, loaded: &LoadResult) -> RecapData {
    let mut days = Vec::new();
    let mut models: HashMap<String, u64> = HashMap::new();
    let mut cost = 0.0;
    let mut any_unpriced_usage = false;
    for day in loaded
        .summaries
        .iter()
        .filter(|day| day.date.year() == year && day.date <= end)
    {
        cost += day.total_cost_usd;
        let tokens = token_total(day);
        if tokens == 0 {
            continue;
        }
        days.push(RecapDay {
            date: day.date,
            tokens,
        });
        if day_has_unpriced_usage(day) {
            any_unpriced_usage = true;
        }
        for (key, usage) in &day.models {
            let tokens = model_tokens(usage);
            if tokens == 0 {
                continue;
            }
            let model = normalize_model_name(key.split("::").next().unwrap_or(key));
            let current = models.entry(model).or_default();
            *current = current.saturating_add(tokens);
        }
    }
    days.sort_by_key(|day| day.date);

    let mut tools: Vec<RecapTool> = loaded
        .source_summaries
        .iter()
        .filter(|(id, _)| is_local_source(id))
        .filter_map(|(id, summaries)| {
            let mut tokens = 0_u64;
            for day in summaries
                .iter()
                .filter(|day| day.date.year() == year && day.date <= end)
            {
                tokens = tokens.saturating_add(token_total(day));
                any_unpriced_usage |= day_has_unpriced_usage(day);
            }
            (tokens > 0).then(|| RecapTool {
                id: id.clone(),
                tokens,
            })
        })
        .collect();
    tools.sort_by(|a, b| b.tokens.cmp(&a.tokens).then_with(|| a.id.cmp(&b.id)));

    let model = models
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
        .and_then(|(name, _)| safe_model_name(&name));

    let cost_usd = (cost > 0.0).then_some(cost);
    let cost_coverage = match (cost_usd.is_some(), any_unpriced_usage) {
        (false, _) => CostCoverage::Unavailable,
        (true, true) => CostCoverage::Partial,
        (true, false) => CostCoverage::Unknown,
    };

    RecapData {
        year,
        end,
        days,
        tools,
        model,
        cost_usd,
        cost_coverage,
    }
}

fn year_end(year: Option<i32>, today: NaiveDate) -> Result<(i32, NaiveDate)> {
    let year = year.unwrap_or(today.year());
    let last = NaiveDate::from_ymd_opt(year, 12, 31)
        .ok_or_else(|| ToktrackError::Config(format!("Invalid recap year: {year}")))?;
    if year < 1000 || year > today.year() {
        return Err(ToktrackError::Config(format!(
            "Recap year must be between 1000 and {}",
            today.year()
        )));
    }
    Ok((year, if year == today.year() { today } else { last }))
}

fn render(data: &RecapData, output: &Path) -> Result<()> {
    let node = std::env::var_os("TOKTRACK_RECAP_NODE");
    let script = std::env::var_os("TOKTRACK_RECAP_SCRIPT");
    let (Some(node), Some(script)) = (node, script) else {
        return Err(ToktrackError::Config(
            "MP4 rendering requires the npm launcher; run: npx toktrack recap".into(),
        ));
    };
    let node = PathBuf::from(node);
    let script = PathBuf::from(script);
    if !node.is_absolute() || !script.is_absolute() || !node.is_file() || !script.is_file() {
        return Err(ToktrackError::Config(
            "Invalid npm recap renderer bridge; run: npx toktrack recap".into(),
        ));
    }
    let mut child = Command::new(&node)
        .arg(&script)
        .arg(output)
        .stdin(Stdio::piped())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()?;
    let write_result = (|| -> Result<()> {
        let mut stdin = child.stdin.take().ok_or_else(|| {
            ToktrackError::Io(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "renderer stdin unavailable",
            ))
        })?;
        serde_json::to_writer(&mut stdin, data)
            .map_err(|error| ToktrackError::Parse(error.to_string()))?;
        stdin.flush()?;
        Ok(())
    })();
    let status = child.wait()?;
    write_result?;
    if !status.success() {
        return Err(ToktrackError::Config(format!(
            "Recap renderer exited with status {status}"
        )));
    }
    Ok(())
}

pub(super) fn run(
    year: Option<i32>,
    output: Option<PathBuf>,
    json: bool,
    remote_options: &RemoteOptions,
) -> Result<()> {
    if !remote_options.remote_names.is_empty() || remote_options.all_remotes {
        return Err(ToktrackError::Config(
            "Recap uses local data only; --remote and --all-remotes are unavailable for private video exports".into(),
        ));
    }
    let (year, end) = year_end(year, Local::now().date_naive())?;
    let loaded = match DataLoaderService::new().load() {
        Ok(loaded) => loaded,
        Err(ToktrackError::Parse(message)) if message == "No usage data found from any CLI" => {
            LoadResult {
                summaries: Vec::new(),
                source_usage: Vec::new(),
                source_summaries: HashMap::new(),
                cache_warning: None,
            }
        }
        Err(error) => return Err(error),
    };
    let data = build_data(year, end, &loaded);
    if json {
        println!(
            "{}",
            serde_json::to_string(&data)
                .map_err(|error| ToktrackError::Parse(error.to_string()))?
        );
    } else if data.days.is_empty() {
        println!("No local usage found for {year}; no video created.");
    } else {
        let output = output.unwrap_or_else(|| PathBuf::from(format!("toktrack-{year}-recap.mp4")));
        render(&data, &output)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::Aggregator;
    use crate::types::{DailySummary, ModelUsage, SourceUsage};
    use std::collections::HashMap;

    fn day(date: (i32, u32, u32), tokens: u64, cost: f64, model: &str) -> DailySummary {
        let mut models = HashMap::new();
        models.insert(
            model.to_string(),
            ModelUsage {
                input_tokens: tokens,
                cost_usd: cost,
                ..Default::default()
            },
        );
        DailySummary {
            date: NaiveDate::from_ymd_opt(date.0, date.1, date.2).unwrap(),
            total_input_tokens: tokens,
            total_output_tokens: 0,
            total_cache_read_tokens: 0,
            total_cache_creation_tokens: 0,
            total_reasoning_tokens: 0,
            total_cache_creation_5m_tokens: 0,
            total_cache_creation_1h_tokens: 0,
            total_web_search_requests: 0,
            total_cost_usd: cost,
            models,
            projects: HashMap::new(),
        }
    }

    #[test]
    fn recap_json_contains_only_year_bounded_aggregate_fields() {
        let first = day((2025, 1, 1), 5, 0.2, "claude-opus-4-5::anthropic");
        let last = day((2025, 12, 31), 8, 0.3, "claude-opus-4-5::anthropic");
        let outside = day((2026, 1, 1), 100, 10.0, "gpt-5::openai");
        let mut source_summaries = HashMap::new();
        source_summaries.insert(
            "claude-code".to_string(),
            vec![first.clone(), last.clone(), outside.clone()],
        );
        let loaded = LoadResult {
            summaries: vec![first, last, outside],
            source_usage: vec![SourceUsage {
                source: "claude-code".into(),
                total_tokens: 113,
                total_cost_usd: 10.5,
                estimated: false,
                supported: true,
            }],
            source_summaries,
            cache_warning: None,
        };
        let end = NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();

        let json = serde_json::to_value(build_data(2025, end, &loaded)).unwrap();

        assert_eq!(
            json,
            serde_json::json!({
                "year": 2025,
                "end": "2025-12-31",
                "days": [
                    {"date": "2025-01-01", "tokens": 5},
                    {"date": "2025-12-31", "tokens": 8}
                ],
                "tools": [{"id": "claude-code", "tokens": 13}],
                "model": "Opus 4.5",
                "cost_usd": 0.5,
                "cost_coverage": "unknown"
            })
        );
    }

    #[test]
    fn recap_marks_unpriced_usage_and_hides_unknown_model() {
        let priced = day((2025, 6, 1), 5, 0.2, "gpt-5::openai");
        let unpriced = day((2025, 6, 2), 9, 0.0, "/home/private/model::provider-secret");
        let loaded = LoadResult {
            summaries: vec![priced, unpriced],
            source_usage: Vec::new(),
            source_summaries: HashMap::new(),
            cache_warning: None,
        };
        let end = NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();

        let json = serde_json::to_value(build_data(2025, end, &loaded)).unwrap();

        assert_eq!(json["cost_coverage"], "partial");
        assert_eq!(json["cost_usd"], 0.2);
        assert!(json["model"].is_null());
        assert!(!json.to_string().contains("private"));
    }

    #[test]
    fn recap_year_end_uses_local_today_and_rejects_future_or_invalid_years() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();

        assert_eq!(year_end(None, today).unwrap(), (2026, today));
        assert_eq!(
            year_end(Some(2025), today).unwrap(),
            (2025, NaiveDate::from_ymd_opt(2025, 12, 31).unwrap())
        );
        assert!(year_end(Some(2027), today).is_err());
        assert!(year_end(Some(0), today).is_err());
        assert!(year_end(Some(99), today).is_err());
    }

    #[test]
    fn recap_counts_cache_and_reasoning_tokens_and_omits_zero_days() {
        let mut active = day((2025, 3, 1), 1, 0.1, "gpt-5::openai");
        active.total_cache_read_tokens = 2;
        active.total_cache_creation_tokens = 3;
        active.total_reasoning_tokens = 4;
        let model = active.models.get_mut("gpt-5::openai").unwrap();
        model.cache_read_tokens = 2;
        model.cache_creation_tokens = 3;
        model.reasoning_tokens = 4;
        let zero = day((2025, 3, 2), 0, 0.0, "unknown");
        let mut sources = HashMap::new();
        sources.insert("codex".into(), vec![active.clone(), zero.clone()]);
        let loaded = LoadResult {
            summaries: vec![active, zero],
            source_usage: Vec::new(),
            source_summaries: sources,
            cache_warning: None,
        };

        let json = serde_json::to_value(build_data(
            2025,
            NaiveDate::from_ymd_opt(2025, 12, 31).unwrap(),
            &loaded,
        ))
        .unwrap();

        assert_eq!(
            json["days"],
            serde_json::json!([{"date":"2025-03-01","tokens":10}])
        );
        assert_eq!(
            json["tools"],
            serde_json::json!([{"id":"codex","tokens":10}])
        );
        assert_eq!(json["model"], "GPT-5");
    }

    #[test]
    fn recap_without_priced_usage_has_null_cost() {
        let unpriced = day((2025, 2, 1), 7, 0.0, "claude-sonnet-4");
        let loaded = LoadResult {
            summaries: vec![unpriced],
            source_usage: Vec::new(),
            source_summaries: HashMap::new(),
            cache_warning: None,
        };

        let json = serde_json::to_value(build_data(
            2025,
            NaiveDate::from_ymd_opt(2025, 12, 31).unwrap(),
            &loaded,
        ))
        .unwrap();

        assert!(json["cost_usd"].is_null());
        assert_eq!(json["cost_coverage"], "unavailable");
    }

    #[test]
    fn recap_rejects_explicit_remote_selection_before_loading() {
        let remote_options = RemoteOptions {
            remote_names: vec!["server".into()],
            all_remotes: false,
            local_only: false,
        };

        let error = run(Some(2025), None, true, &remote_options).unwrap_err();

        assert!(error.to_string().contains("local data only"));
    }

    #[test]
    fn recap_model_name_rejects_unbounded_numeric_identifiers() {
        assert_eq!(safe_model_name("gpt-123456789012345"), None);
    }

    #[test]
    fn recap_combines_same_model_across_providers_before_ranking() {
        let first = day((2025, 7, 1), 5, 0.1, "gpt-5.5::provider-one");
        let second = day((2025, 7, 2), 5, 0.1, "gpt-5-5::provider-two");
        let third = day((2025, 7, 3), 8, 0.1, "claude-opus-4-5");
        let loaded = LoadResult {
            summaries: vec![first, second, third],
            source_usage: Vec::new(),
            source_summaries: HashMap::new(),
            cache_warning: None,
        };

        let json = serde_json::to_value(build_data(
            2025,
            NaiveDate::from_ymd_opt(2025, 12, 31).unwrap(),
            &loaded,
        ))
        .unwrap();

        assert_eq!(json["model"], "GPT-5.5");
    }

    #[test]
    fn recap_sums_daily_cost_even_when_a_day_has_no_token_usage() {
        let active = day((2025, 8, 1), 5, 0.1, "gpt-5");
        let charge_only = day((2025, 8, 2), 0, 0.25, "unknown");
        let loaded = LoadResult {
            summaries: vec![active, charge_only],
            source_usage: Vec::new(),
            source_summaries: HashMap::new(),
            cache_warning: None,
        };

        let json = serde_json::to_value(build_data(
            2025,
            NaiveDate::from_ymd_opt(2025, 12, 31).unwrap(),
            &loaded,
        ))
        .unwrap();

        assert_eq!(json["cost_usd"], 0.35);
        assert_eq!(json["days"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn recap_positive_aggregate_cost_has_unknown_entry_coverage() {
        let priced_total = day((2025, 9, 1), 10, 0.4, "gpt-5");
        let loaded = LoadResult {
            summaries: vec![priced_total],
            source_usage: Vec::new(),
            source_summaries: HashMap::new(),
            cache_warning: None,
        };

        let json = serde_json::to_value(build_data(
            2025,
            NaiveDate::from_ymd_opt(2025, 12, 31).unwrap(),
            &loaded,
        ))
        .unwrap();

        assert_eq!(json["cost_usd"], 0.4);
        assert_eq!(json["cost_coverage"], "unknown");
        assert!(!json.as_object().unwrap().contains_key("partial_cost"));
    }

    #[test]
    fn recap_marks_unpriced_local_source_partial_after_same_model_merge() {
        let unpriced = day((2025, 9, 1), 5, 0.0, "gpt-5");
        let priced = day((2025, 9, 1), 7, 0.3, "gpt-5");
        let remote = day((2025, 9, 1), 100, 0.0, "gpt-5");
        let loaded = LoadResult {
            summaries: Aggregator::merge_by_date(vec![unpriced.clone(), priced.clone()]),
            source_usage: Vec::new(),
            source_summaries: HashMap::from([
                ("codex".into(), vec![unpriced]),
                ("antigravity".into(), vec![priced]),
                ("codex@devbox".into(), vec![remote]),
            ]),
            cache_warning: None,
        };

        let json = serde_json::to_value(build_data(
            2025,
            NaiveDate::from_ymd_opt(2025, 12, 31).unwrap(),
            &loaded,
        ))
        .unwrap();

        assert_eq!(
            json["days"],
            serde_json::json!([{"date":"2025-09-01","tokens":12}])
        );
        assert_eq!(json["cost_usd"], 0.3);
        assert_eq!(json["cost_coverage"], "partial");
        assert_eq!(json["tools"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn recap_coverage_ignores_remote_outside_year_future_and_zero_token_days() {
        let priced = day((2025, 12, 14), 7, 0.3, "gpt-5");
        let last_year = day((2024, 12, 31), 5, 0.0, "gpt-5");
        let future = day((2025, 12, 15), 5, 0.0, "gpt-5");
        let zero = day((2025, 12, 13), 0, 0.0, "gpt-5");
        let remote = day((2025, 12, 14), 5, 0.0, "gpt-5");
        let loaded = LoadResult {
            summaries: vec![
                priced.clone(),
                last_year.clone(),
                future.clone(),
                zero.clone(),
            ],
            source_usage: Vec::new(),
            source_summaries: HashMap::from([
                ("codex".into(), vec![priced, last_year, future, zero]),
                ("codex@devbox".into(), vec![remote]),
            ]),
            cache_warning: None,
        };

        let json = serde_json::to_value(build_data(
            2025,
            NaiveDate::from_ymd_opt(2025, 12, 14).unwrap(),
            &loaded,
        ))
        .unwrap();

        assert_eq!(
            json["days"],
            serde_json::json!([{"date":"2025-12-14","tokens":7}])
        );
        assert_eq!(json["cost_usd"], 0.3);
        assert_eq!(json["cost_coverage"], "unknown");
        assert_eq!(
            json["tools"],
            serde_json::json!([{"id":"codex","tokens":7}])
        );
    }
}

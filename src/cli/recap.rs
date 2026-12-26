use std::collections::HashMap;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use chrono::{Datelike, Local, NaiveDate};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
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
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    hide_cost: bool,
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
        hide_cost: false,
    }
}

impl RecapData {
    fn hide_cost(&mut self) {
        self.hide_cost = true;
        self.cost_usd = None;
        self.cost_coverage = CostCoverage::Unavailable;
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

fn render(data: &RecapData, output: &Path, share: bool) -> Result<Option<String>> {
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
    let mut command = Command::new(&node);
    command
        .arg(&script)
        .arg(output)
        .stdin(Stdio::piped())
        .stderr(Stdio::inherit());
    if share {
        command
            .env("TOKTRACK_RECAP_SHARE", "1")
            .stdout(Stdio::piped());
    } else {
        command
            .env_remove("TOKTRACK_RECAP_SHARE")
            .stdout(Stdio::inherit());
    }
    let mut child = command.spawn()?;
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
    let rendered = if share {
        let output = child.wait_with_output()?;
        (output.status, Some(output.stdout))
    } else {
        (child.wait()?, None)
    };
    write_result?;
    if !rendered.0.success() {
        return Err(ToktrackError::Config(format!(
            "Recap renderer exited with status {}",
            rendered.0
        )));
    }
    Ok(rendered.1.and_then(|bytes| validate_share_text(&bytes)))
}

fn can_share(no_share: bool) -> bool {
    !no_share
        && io::stdin().is_terminal()
        && io::stdout().is_terminal()
        && io::stderr().is_terminal()
        && std::env::var_os("CI").is_none()
        && !std::env::var("TERM").is_ok_and(|term| term.eq_ignore_ascii_case("dumb"))
}

fn validate_share_text(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() || bytes.len() > 8192 {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    if text.trim().is_empty()
        || text.ends_with('\n')
        || text.chars().any(|c| c.is_control() && c != '\n')
        || text
            .chars()
            .any(|c| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
    {
        return None;
    }
    Some(text.to_string())
}

#[derive(Debug, PartialEq, Eq)]
enum ShareAction {
    Copy,
    ShowFile,
    Preview,
    Quit,
    Ignore,
}

fn share_action(key: KeyEvent) -> ShareAction {
    if key.kind != KeyEventKind::Press {
        return ShareAction::Ignore;
    }
    match (key.code, key.modifiers) {
        (KeyCode::Esc | KeyCode::Enter, _) => ShareAction::Quit,
        (KeyCode::Char('c' | 'C'), modifiers) if modifiers.contains(KeyModifiers::CONTROL) => {
            ShareAction::Quit
        }
        (KeyCode::Char('c'), KeyModifiers::NONE) => ShareAction::Copy,
        (KeyCode::Char('f'), KeyModifiers::NONE) => ShareAction::ShowFile,
        (KeyCode::Char('p'), KeyModifiers::NONE) => ShareAction::Preview,
        (KeyCode::Char('q'), KeyModifiers::NONE) => ShareAction::Quit,
        _ => ShareAction::Ignore,
    }
}

struct RawMode;

impl RawMode {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        Ok(Self)
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
    }
}

fn open_saved_file(path: &Path, reveal: bool) -> io::Result<bool> {
    #[cfg(target_os = "macos")]
    let command = {
        let mut command = Command::new("open");
        if reveal {
            command.arg("-R");
        }
        command.arg(path);
        command
    };
    #[cfg(target_os = "windows")]
    let command = if reveal {
        let mut command = Command::new("explorer.exe");
        command.arg(format!("/select,{}", path.display()));
        command
    } else {
        let mut command = Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler").arg(path);
        command
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let command = {
        let mut command = Command::new("xdg-open");
        command.arg(if reveal {
            path.parent().unwrap_or(path)
        } else {
            path
        });
        command
    };
    run_opener(command, OPENER_WAIT)
}

/// How long to wait for the opener to fail before treating it as a running viewer.
const OPENER_WAIT: Duration = Duration::from_millis(300);

/// `Ok(true)` if the opener exited successfully within `wait`, `Ok(false)` if it
/// is still running by then.
fn run_opener(mut command: Command, wait: Duration) -> io::Result<bool> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(true),
            Ok(Some(status)) => {
                return Err(io::Error::other(format!(
                    "opener exited with status {status}"
                )))
            }
            Ok(None) if started.elapsed() < wait => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Ok(None) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                return Ok(false);
            }
            Err(error) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                return Err(error);
            }
        }
    }
}

fn open_feedback(reveal: bool, result: io::Result<bool>, path: &Path) -> String {
    match (reveal, result) {
        (true, Ok(true)) => "Opened file location.".to_string(),
        (true, Ok(false)) => format!("Opening file location. Saved at {}", path.display()),
        (true, Err(_)) => format!("Could not show file. Saved at {}", path.display()),
        (false, Ok(true)) => "Opened preview.".to_string(),
        (false, Ok(false)) => "Opening preview.".to_string(),
        (false, Err(_)) => "Could not open preview. Press [f] to find the MP4.".to_string(),
    }
}

fn show_share_menu(year: i32, post: &str, output: &Path) -> io::Result<()> {
    let path = std::fs::canonicalize(output).unwrap_or_else(|_| output.to_path_buf());
    println!("\n  {} RECAP · READY TO SHARE\n", year);
    println!("{post}");
    println!("\n  [c] Copy post   [f] Show file   [p] Preview   [q] Quit");
    io::stdout().flush()?;
    let _raw = RawMode::enter()?;
    loop {
        let Event::Key(key) = event::read()? else {
            continue;
        };
        let result = match share_action(key) {
            ShareAction::Quit => break,
            ShareAction::Ignore => continue,
            ShareAction::Copy => {
                if crate::tui::recap::copy_text(post) {
                    "Copied post.".to_string()
                } else {
                    "Could not copy post. Select the text above to copy it.".to_string()
                }
            }
            ShareAction::ShowFile => open_feedback(true, open_saved_file(&path, true), &path),
            ShareAction::Preview => open_feedback(false, open_saved_file(&path, false), &path),
        };
        print!("\r\n  {result}\r\n");
        io::stdout().flush()?;
    }
    print!("\r\n");
    io::stdout().flush()
}

pub(super) fn run(
    year: Option<i32>,
    output: Option<PathBuf>,
    json: bool,
    no_share: bool,
    hide_cost: bool,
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
    let mut data = build_data(year, end, &loaded);
    if hide_cost {
        data.hide_cost();
    }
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
        let share = can_share(no_share);
        let post = render(&data, &output, share)?;
        if let Some(post) = post {
            if let Err(error) = show_share_menu(year, &post, &output) {
                eprintln!(
                    "Share menu unavailable: {error}. Recap saved at {}",
                    output.display()
                );
            }
        } else if share {
            eprintln!(
                "Share post unavailable. Recap saved at {}",
                output.display()
            );
        }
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

        let error = run(Some(2025), None, true, false, false, &remote_options).unwrap_err();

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

    #[test]
    fn hide_cost_scrubs_renderer_input_without_changing_default_json() {
        let priced = day((2025, 6, 1), 8, 1.25, "gpt-5");
        let loaded = LoadResult {
            summaries: vec![priced],
            source_usage: Vec::new(),
            source_summaries: HashMap::new(),
            cache_warning: None,
        };
        let mut data = build_data(
            2025,
            NaiveDate::from_ymd_opt(2025, 12, 31).unwrap(),
            &loaded,
        );
        let default = serde_json::to_value(&data).unwrap();
        assert_eq!(default["cost_usd"], 1.25);
        assert!(default.get("hide_cost").is_none());

        data.hide_cost();
        let hidden = serde_json::to_value(&data).unwrap();
        assert_eq!(hidden["hide_cost"], true);
        assert!(hidden["cost_usd"].is_null());
        assert_eq!(hidden["cost_coverage"], "unavailable");
    }

    #[test]
    fn share_text_rejects_empty_invalid_or_terminal_control_output() {
        assert_eq!(
            validate_share_text(b"A short post\nWith two lines"),
            Some("A short post\nWith two lines".into())
        );
        for invalid in [b"".as_slice(), b" \n ", b"hello\n", b"\x1b[31mred", b"\xff"] {
            assert!(validate_share_text(invalid).is_none());
        }
        assert!(validate_share_text(&vec![b'x'; 8193]).is_none());
    }

    #[test]
    fn share_keys_require_explicit_actions_and_exit_on_standard_keys() {
        let key = |code, modifiers| KeyEvent::new(code, modifiers);
        assert_eq!(
            share_action(key(KeyCode::Char('c'), KeyModifiers::NONE)),
            ShareAction::Copy
        );
        assert_eq!(
            share_action(key(KeyCode::Char('f'), KeyModifiers::NONE)),
            ShareAction::ShowFile
        );
        assert_eq!(
            share_action(key(KeyCode::Char('p'), KeyModifiers::NONE)),
            ShareAction::Preview
        );
        for code in [KeyCode::Char('q'), KeyCode::Esc, KeyCode::Enter] {
            assert_eq!(
                share_action(key(code, KeyModifiers::NONE)),
                ShareAction::Quit
            );
        }
        assert_eq!(
            share_action(key(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            ShareAction::Quit
        );
        assert_eq!(
            share_action(key(KeyCode::Char('x'), KeyModifiers::NONE)),
            ShareAction::Ignore
        );
    }

    #[test]
    fn opener_fixture() {
        if std::env::var_os("TOKTRACK_TEST_OPEN_FAIL").is_some() {
            panic!("opener failed");
        }
        if let Some(marker) = std::env::var_os("TOKTRACK_TEST_OPEN_MARKER") {
            std::thread::sleep(Duration::from_secs(1));
            std::fs::write(marker, "viewer finished").unwrap();
        }
        if let Some(marker) = std::env::var_os("TOKTRACK_TEST_OPEN_STDIN_MARKER") {
            use std::io::Read;
            let mut input = Vec::new();
            io::stdin().read_to_end(&mut input).unwrap();
            std::fs::write(marker, if input.is_empty() { "eof" } else { "input" }).unwrap();
        }
    }

    #[test]
    fn opener_returns_while_viewer_runs_and_keeps_it_alive() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("viewer-finished");
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "cli::recap::tests::opener_fixture"])
            .env("TOKTRACK_TEST_OPEN_MARKER", &marker);

        let started = Instant::now();
        assert!(!run_opener(command, OPENER_WAIT).unwrap());

        assert!(started.elapsed() < Duration::from_millis(900));
        while !marker.exists() && started.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(std::fs::read_to_string(marker).unwrap(), "viewer finished");
    }

    #[test]
    fn opener_detaches_terminal_input() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("stdin-result");
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "cli::recap::tests::opener_fixture"])
            .env("TOKTRACK_TEST_OPEN_STDIN_MARKER", &marker)
            .stdin(Stdio::piped());

        let started = Instant::now();
        run_opener(command, OPENER_WAIT).unwrap();

        while !marker.exists() && started.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(std::fs::read_to_string(marker).unwrap(), "eof");
    }

    #[test]
    fn opener_feedback_shows_one_path_only_for_file_location_fallback() {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "cli::recap::tests::opener_fixture"])
            .env("TOKTRACK_TEST_OPEN_FAIL", "1");
        // Starting the test binary and panicking with a backtrace can take longer
        // than `OPENER_WAIT` on a Windows runner.
        let result = run_opener(command, Duration::from_secs(30));
        let path = Path::new("/private/very/long/path/recap.mp4");

        assert!(result.is_err());
        assert_eq!(
            open_feedback(false, result, path),
            "Could not open preview. Press [f] to find the MP4."
        );
        assert_eq!(
            open_feedback(true, Err(io::Error::other("failure")), path),
            "Could not show file. Saved at /private/very/long/path/recap.mp4"
        );
        assert_eq!(open_feedback(false, Ok(false), path), "Opening preview.");
        assert_eq!(
            open_feedback(true, Ok(false), path),
            "Opening file location. Saved at /private/very/long/path/recap.mp4"
        );
        assert_eq!(open_feedback(true, Ok(true), path), "Opened file location.");
    }
}

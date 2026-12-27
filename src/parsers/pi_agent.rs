//! PI Agent JSONL parser
//!
//! # Branch counting policy
//!
//! PI Agent v2/v3 sessions form a parent/child tree via `parentId`. The
//! `/tree` command lets multiple assistant messages share the same parent
//! within a single file (divergent branches). Each such message represents
//! a real, billed API call, so we count **all** assistant messages found
//! in a file — including those on abandoned branches.
//!
//! The `/fork` command produces a new session file that copies its parent's
//! history. The copies keep their entry id and timestamp but get a new session
//! id, so entries are deduplicated by id and timestamp.
//!
//! # Usage outside assistant messages
//!
//! `compaction`, `branch_summary` and `usage` lines (e.g. cache warming) carry
//! their own top-level `usage`, and a `toolResult` message may carry one too.
//! Pi adds all of them to its session totals. Only `usage` lines name a model.

use crate::types::{Result, ToktrackError, UsageEntry};
use chrono::{DateTime, TimeZone, Utc};
use serde::Deserialize;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use super::CLIParser;

/// Event line in PI Agent JSONL sessions
#[derive(Deserialize)]
struct PiAgentLine<'a> {
    #[serde(rename = "type")]
    line_type: &'a str,
    id: Option<&'a str>,
    timestamp: Option<&'a str>,
    message: Option<PiAgentMessage<'a>>,
    /// Set, with `usage`, on lines that record a model call without a message.
    model: Option<&'a str>,
    provider: Option<&'a str>,
    usage: Option<PiAgentUsage>,
    /// Working directory of the session (present on the leading `session` line)
    /// — used as the project identifier. Verified against live PI Agent v3
    /// session files (top-level `"cwd"` on the `session` line).
    cwd: Option<&'a str>,
}

#[derive(Deserialize)]
struct PiAgentMessage<'a> {
    role: Option<&'a str>,
    model: Option<&'a str>,
    provider: Option<&'a str>,
    usage: Option<PiAgentUsage>,
}

#[derive(Deserialize)]
struct PiAgentUsage {
    #[serde(default)]
    input: u64,
    #[serde(default)]
    output: u64,
    #[serde(rename = "cacheRead", default)]
    cache_read: u64,
    #[serde(rename = "cacheWrite", default)]
    cache_write: u64,
    cost: Option<PiAgentCost>,
}

#[derive(Deserialize)]
struct PiAgentCost {
    total: Option<f64>,
}

/// Parsed parser state for one line
struct PiAgentEvent {
    timestamp: DateTime<Utc>,
    message_id: Option<String>,
    model: Option<String>,
    provider: Option<String>,
    usage: PiAgentUsage,
}

enum ParseResult {
    Skip,
    Session { cwd: Option<String> },
    Usage(PiAgentEvent),
}

/// Parser for PI Agent usage data
pub struct PiAgentParser {
    data_dir: PathBuf,
}

impl PiAgentParser {
    /// Create a new parser with default data directory (~/.pi/agent/sessions/).
    ///
    /// Honors `PI_CODING_AGENT_SESSION_DIR` (== `--session-dir`, canonical since
    /// v0.71.0) with precedence over the legacy `PI_AGENT_DIR`.
    pub fn new() -> Self {
        let data_dir =
            super::discovery::first_env_dir(&["PI_CODING_AGENT_SESSION_DIR", "PI_AGENT_DIR"])
                .or_else(|| {
                    directories::BaseDirs::new()
                        .map(|d| d.home_dir().join(".pi").join("agent").join("sessions"))
                })
                .unwrap_or_else(|| {
                    eprintln!("[toktrack] Warning: Could not determine home directory");
                    PathBuf::from(".")
                });

        Self { data_dir }
    }

    /// Create a parser with a custom data directory (for testing)
    #[allow(dead_code)]
    pub fn with_data_dir(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }

    /// Parse a single JSONL line
    fn parse_line(&self, line: &mut [u8]) -> ParseResult {
        if line.is_empty() {
            return ParseResult::Skip;
        }

        let line_data: PiAgentLine = match simd_json::from_slice(line) {
            Ok(data) => data,
            Err(_) => return ParseResult::Skip,
        };

        let (model, provider, usage) = match line_data.line_type {
            "session" => {
                return ParseResult::Session {
                    cwd: line_data.cwd.map(String::from),
                };
            }
            "message" => {
                let message = match line_data.message {
                    Some(message) => message,
                    None => return ParseResult::Skip,
                };

                if !matches!(message.role, Some("assistant" | "toolResult")) {
                    return ParseResult::Skip;
                }

                (message.model, message.provider, message.usage)
            }
            "compaction" | "branch_summary" | "usage" => {
                (line_data.model, line_data.provider, line_data.usage)
            }
            _ => return ParseResult::Skip,
        };

        let (Some(usage), Some(timestamp)) = (usage, line_data.timestamp.and_then(parse_timestamp))
        else {
            return ParseResult::Skip;
        };

        ParseResult::Usage(PiAgentEvent {
            timestamp,
            message_id: line_data.id.map(String::from),
            model: model.map(String::from),
            provider: provider.map(String::from),
            usage,
        })
    }
}

fn parse_timestamp(value: &str) -> Option<DateTime<Utc>> {
    if let Ok(ts) = DateTime::parse_from_rfc3339(value) {
        return Some(ts.with_timezone(&Utc));
    }

    value
        .parse::<i64>()
        .ok()
        .and_then(|ms| Utc.timestamp_millis_opt(ms).single())
}

impl Default for PiAgentParser {
    fn default() -> Self {
        Self::new()
    }
}

impl CLIParser for PiAgentParser {
    fn name(&self) -> &str {
        "pi-agent"
    }

    fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    fn file_pattern(&self) -> &str {
        "**/*.jsonl"
    }

    fn parse_file(&self, path: &Path) -> Result<Vec<UsageEntry>> {
        let file = File::open(path).map_err(ToktrackError::Io)?;
        let reader = BufReader::new(file);
        let mut entries = Vec::new();
        let mut current_project: Option<String> = None;

        for line_result in reader.lines() {
            let line = match line_result {
                Ok(l) => l,
                Err(_) => continue,
            };

            let mut line_bytes = line.into_bytes();
            match self.parse_line(&mut line_bytes) {
                ParseResult::Skip => {}
                ParseResult::Session { cwd } => {
                    if cwd.is_some() {
                        current_project = cwd;
                    }
                }
                ParseResult::Usage(event) => {
                    entries.push(UsageEntry {
                        price_modifiers: Default::default(),
                        timestamp: event.timestamp,
                        model: event.model,
                        input_tokens: event.usage.input,
                        output_tokens: event.usage.output,
                        cache_read_tokens: event.usage.cache_read,
                        cache_creation_tokens: event.usage.cache_write,
                        reasoning_tokens: 0,
                        cache_creation_5m_tokens: 0,
                        cache_creation_1h_tokens: 0,
                        web_search_requests: 0,
                        web_fetch_requests: 0,
                        reported_total_tokens: None,
                        cost_usd: event.usage.cost.and_then(|c| c.total),
                        message_id: event.message_id,
                        request_id: Some(event.timestamp.to_rfc3339()),
                        source: Some("pi-agent".into()),
                        provider: event.provider,
                        project: current_project.clone(),
                    });
                }
            }
        }

        Ok(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture_path(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("pi_agent")
            .join(name)
    }

    #[test]
    fn test_parse_pi_agent_jsonl() {
        let parser = PiAgentParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("sample-session.jsonl"))
            .unwrap();

        assert_eq!(entries.len(), 1);
    }

    #[test]
    fn test_parse_pi_agent_assistant_fields() {
        let parser = PiAgentParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("sample-session.jsonl"))
            .unwrap();

        let entry = &entries[0];
        assert_eq!(entry.model, Some("gpt-5.3-codex".to_string()));
        assert_eq!(entry.provider, Some("openai-codex".to_string()));
        assert_eq!(entry.input_tokens, 1224);
        assert_eq!(entry.output_tokens, 189);
        assert_eq!(entry.message_id, Some("9687b1d5".to_string()));
        assert_eq!(
            entry.request_id,
            Some("2026-03-02T09:05:46.893+00:00".to_string())
        );
        assert_eq!(entry.cost_usd, Some(0.004788));
    }

    #[test]
    fn test_parse_pi_agent_extracts_project_from_session_cwd() {
        let parser = PiAgentParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("sample-session.jsonl"))
            .unwrap();

        assert_eq!(entries[0].project.as_deref(), Some("/tmp/example-project"));
    }

    #[test]
    fn test_parse_pi_agent_skips_non_assistant_lines() {
        let parser = PiAgentParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("sample-session.jsonl"))
            .unwrap();

        assert_eq!(entries.len(), 1);
    }

    #[test]
    fn test_parser_name() {
        let parser = PiAgentParser::new();
        assert_eq!(parser.name(), "pi-agent");
    }

    #[test]
    fn test_parser_file_pattern() {
        let parser = PiAgentParser::new();
        assert_eq!(parser.file_pattern(), "**/*.jsonl");
    }

    #[test]
    fn test_pi_session_dir_env_takes_precedence() {
        let saved_s = std::env::var("PI_CODING_AGENT_SESSION_DIR").ok();
        let saved_a = std::env::var("PI_AGENT_DIR").ok();
        std::env::set_var("PI_AGENT_DIR", "/tmp/toktrack-pi-legacy");
        std::env::set_var("PI_CODING_AGENT_SESSION_DIR", "/tmp/toktrack-pi-session");
        assert_eq!(
            PiAgentParser::new().data_dir(),
            Path::new("/tmp/toktrack-pi-session")
        );
        match saved_s {
            Some(v) => std::env::set_var("PI_CODING_AGENT_SESSION_DIR", v),
            None => std::env::remove_var("PI_CODING_AGENT_SESSION_DIR"),
        }
        match saved_a {
            Some(v) => std::env::set_var("PI_AGENT_DIR", v),
            None => std::env::remove_var("PI_AGENT_DIR"),
        }
    }

    #[test]
    fn test_parse_nonexistent_file() {
        let parser = PiAgentParser::new();
        let result = parser.parse_file(Path::new("/nonexistent/file.jsonl"));
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_line_cost_extracted_from_total() {
        let parser = PiAgentParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("sample-session.jsonl"))
            .unwrap();

        assert_eq!(entries[0].cost_usd, Some(0.004788));
    }

    #[test]
    fn test_parse_timestamp_from_ms_or_rfc3339() {
        assert!(parse_timestamp("2026-02-20T10:00:00Z").is_some());
        assert!(parse_timestamp("1708425600000").is_some());
        assert!(parse_timestamp("invalid").is_none());
    }

    #[test]
    fn test_counts_usage_logged_outside_assistant_messages() {
        let ts = r#""timestamp":"2026-12-12T23:49:30.669Z""#;
        let usage = |input: u64| {
            format!(
                r#""usage":{{"input":{input},"output":2,"cacheRead":3,"cacheWrite":4,"cost":{{"total":0.5}}}}"#
            )
        };
        let lines = [
            r#"{"type":"session","id":"s","cwd":"/p"}"#.to_string(),
            format!(
                r#"{{"type":"compaction","id":"a",{ts},"summary":"x",{}}}"#,
                usage(10)
            ),
            format!(r#"{{"type":"branch_summary","id":"b",{ts},{}}}"#, usage(20)),
            format!(
                r#"{{"type":"usage","id":"c",{ts},"provider":"anthropic","model":"claude-opus-4-5",{}}}"#,
                usage(30)
            ),
            format!(
                r#"{{"type":"message","id":"d",{ts},"message":{{"role":"toolResult",{}}}}}"#,
                usage(40)
            ),
            // No usage recorded: nothing to count.
            format!(r#"{{"type":"compaction","id":"e",{ts},"summary":"x"}}"#),
            format!(r#"{{"type":"message","id":"f",{ts},"message":{{"role":"toolResult"}}}}"#),
        ];
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("s.jsonl");
        std::fs::write(&path, lines.join("\n")).unwrap();

        let entries = PiAgentParser::with_data_dir(temp.path().to_path_buf())
            .parse_all()
            .unwrap();
        let inputs: Vec<u64> = entries.iter().map(|e| e.input_tokens).collect();
        assert_eq!(inputs, [10, 20, 30, 40]);
        assert!(entries
            .iter()
            .all(|e| e.total_tokens() == e.input_tokens + 9
                && e.cost_usd == Some(0.5)
                && e.project.as_deref() == Some("/p")));
        // Only `usage` lines name their model.
        assert_eq!(entries[0].model, None);
        assert_eq!(entries[2].model.as_deref(), Some("claude-opus-4-5"));
        assert_eq!(entries[2].provider.as_deref(), Some("anthropic"));
    }

    #[test]
    fn test_fork_copies_are_counted_once() {
        // `/fork` copies entries unchanged under a new session id. Entry ids are
        // short, so the same id at another time is a different entry.
        let entry = |ts: &str| {
            format!(
                r#"{{"type":"message","id":"a1","timestamp":"{ts}","message":{{"role":"assistant","model":"m","usage":{{"input":10}}}}}}"#
            )
        };
        let temp = tempfile::tempdir().unwrap();
        for (session, extra) in [("p", None), ("f", Some(entry("2026-12-13T00:00:00Z")))] {
            let mut lines = vec![
                format!(r#"{{"type":"session","id":"{session}","cwd":"/p"}}"#),
                entry("2026-12-12T00:00:00Z"),
            ];
            lines.extend(extra);
            std::fs::write(
                temp.path().join(format!("{session}.jsonl")),
                lines.join("\n"),
            )
            .unwrap();
        }
        let entries = PiAgentParser::with_data_dir(temp.path().to_path_buf())
            .parse_all()
            .unwrap();
        let mut days: Vec<String> = entries
            .iter()
            .map(|e| e.timestamp.date_naive().to_string())
            .collect();
        days.sort();
        assert_eq!(days, ["2026-12-12", "2026-12-13"]);
    }
}

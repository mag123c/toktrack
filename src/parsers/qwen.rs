//! Qwen Code parser
//!
//! Qwen Code ≥ 0.18 writes a Claude-Code-style session log to
//! `~/.qwen/projects/<slug>/chats/<uuid>.jsonl`. Each line is a typed record
//! (`user` / `system` / `assistant` / `tool_result`); only `assistant` lines
//! carry token usage, in a top-level `usageMetadata` object. The same counts
//! are also emitted on a `system` / `ui_telemetry` `qwen-code.api_response`
//! line — we read only the `assistant` line so each turn is counted once.
//! Archived sessions move to `chats/archive/`, and subagents log to
//! `projects/<slug>/subagents/<sessionId>/agent-<id>.jsonl`.
//!
//! Older Qwen Code (≤ 0.17) used the Gemini-CLI fork format under
//! `~/.qwen/tmp/<hash>/chats/`. That layout is still collected here and parsed
//! via the Gemini-format reader (`source = "qwen"`) so historical data survives
//! the migration.

use crate::types::{Result, ToktrackError, UsageEntry};
use chrono::{DateTime, Utc};
use serde::Deserialize;

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use super::{CLIParser, GeminiParser};

/// A single line of the new-format session log. Field presence determines the
/// record type at runtime; only `assistant` + `usageMetadata` lines are usage.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct QwenLine<'a> {
    #[serde(default, borrow)]
    uuid: Option<&'a str>,
    #[serde(default, borrow)]
    timestamp: Option<&'a str>,
    #[serde(default, rename = "type", borrow)]
    line_type: Option<&'a str>,
    #[serde(default, borrow)]
    cwd: Option<&'a str>,
    #[serde(default, borrow)]
    model: Option<&'a str>,
    #[serde(default)]
    usage_metadata: Option<QwenUsageMetadata>,
}

/// `agent-<id>.meta.json` next to a subagent transcript, whose lines name no model.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct QwenAgentMeta {
    #[serde(default)]
    model: Option<String>,
    /// Foreground runs record the model only here.
    #[serde(default)]
    persisted_cli_flags: Option<QwenAgentCliFlags>,
}

#[derive(Deserialize)]
struct QwenAgentCliFlags {
    #[serde(default)]
    model: Option<String>,
}

fn subagent_model(transcript: &Path) -> Option<String> {
    let is_subagent = transcript.file_name()?.to_str()?.starts_with("agent-");
    if !is_subagent {
        return None;
    }
    let mut bytes = std::fs::read(transcript.with_extension("meta.json")).ok()?;
    let meta: QwenAgentMeta = simd_json::from_slice(&mut bytes).ok()?;
    meta.model
        .filter(|m| !m.is_empty())
        .or_else(|| meta.persisted_cli_flags?.model.filter(|m| !m.is_empty()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct QwenUsageMetadata {
    #[serde(default)]
    prompt_token_count: u64,
    #[serde(default)]
    candidates_token_count: u64,
    #[serde(default)]
    cached_content_token_count: u64,
    #[serde(default)]
    thoughts_token_count: u64,
    #[serde(default)]
    total_token_count: Option<u64>,
}

/// Parser for Qwen Code usage data.
pub struct QwenParser {
    /// `~/.qwen` root (or `$QWEN_RUNTIME_DIR` / `$QWEN_HOME`). New-format logs
    /// live under `projects/`, legacy logs under `tmp/*/chats/`.
    data_dir: PathBuf,
    source: &'static str,
}

impl QwenParser {
    /// Create a parser with the default data directory.
    ///
    /// Honors `QWEN_RUNTIME_DIR` then `QWEN_HOME` (either overrides `~/.qwen`).
    pub fn new() -> Self {
        let root = super::discovery::first_env_dir(&["QWEN_RUNTIME_DIR", "QWEN_HOME"])
            .unwrap_or_else(|| {
                directories::BaseDirs::new()
                    .map(|d| d.home_dir().join(".qwen"))
                    .unwrap_or_else(|| {
                        eprintln!("[toktrack] Warning: Could not determine home directory");
                        PathBuf::from(".")
                    })
            });
        Self {
            data_dir: root,
            source: "qwen",
        }
    }

    /// Create a parser rooted at a custom `.qwen` directory (for testing).
    #[allow(dead_code)] // Used in tests
    pub fn with_data_dir(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            source: "qwen",
        }
    }

    /// True when `path` is a legacy Gemini-fork log (`tmp/*/chats/...`) rather
    /// than a new-format `projects/*/chats/...` log.
    fn is_legacy_path(&self, path: &Path) -> bool {
        // Scan only the portion below `data_dir` so a home dir that itself
        // contains a "projects" component can't misroute a legacy `tmp/` file.
        let rel = path.strip_prefix(&self.data_dir).unwrap_or(path);
        !rel.components()
            .any(|c| c.as_os_str().eq_ignore_ascii_case("projects"))
    }

    /// Parse a new-format session or subagent `.jsonl` file under `projects/`.
    fn parse_new_jsonl(&self, path: &Path) -> Result<Vec<UsageEntry>> {
        let file = File::open(path).map_err(ToktrackError::Io)?;
        let reader = BufReader::new(file);
        let mut entries = Vec::new();
        // Read on the first usage line that needs it, at most once per file.
        let mut sidecar_model: Option<Option<String>> = None;

        for line_result in reader.lines() {
            let line = match line_result {
                Ok(l) => l,
                Err(_) => continue,
            };
            if line.trim().is_empty() {
                continue;
            }

            let mut bytes = line.into_bytes();
            let parsed: QwenLine = match simd_json::from_slice(&mut bytes) {
                Ok(v) => v,
                Err(_) => continue,
            };

            // Only `assistant` lines carry usage. The same counts also appear on
            // a `ui_telemetry` `api_response` line; reading just `assistant`
            // avoids double-counting each turn.
            if parsed.line_type != Some("assistant") {
                continue;
            }
            let usage = match parsed.usage_metadata {
                Some(u) => u,
                None => continue,
            };

            let ts_str = match parsed.timestamp {
                Some(s) => s,
                None => continue,
            };
            let timestamp = match DateTime::parse_from_rfc3339(ts_str) {
                Ok(dt) => dt.with_timezone(&Utc),
                Err(_) => {
                    eprintln!(
                        "[toktrack] Warning: Invalid timestamp '{}', skipping entry",
                        ts_str
                    );
                    continue;
                }
            };

            entries.push(UsageEntry {
                fast_speed: false,
                timestamp,
                model: parsed.model.map(String::from).or_else(|| {
                    sidecar_model
                        .get_or_insert_with(|| subagent_model(path))
                        .clone()
                }),
                // `promptTokenCount` (Gemini semantics) INCLUDES cached tokens;
                // subtract so input_tokens is billable non-cached input and
                // cached isn't double-charged.
                input_tokens: usage
                    .prompt_token_count
                    .saturating_sub(usage.cached_content_token_count),
                // `candidatesTokenCount` (Gemini usageMetadata semantics) INCLUDES
                // `thoughtsTokenCount`; subtract so reasoning isn't double-counted
                // and total_tokens() reconciles with `totalTokenCount`. (This is the
                // opposite of the legacy Gemini JSONL format, where `tokens.thoughts`
                // is a separate, additive field.)
                output_tokens: usage
                    .candidates_token_count
                    .saturating_sub(usage.thoughts_token_count),
                cache_read_tokens: usage.cached_content_token_count,
                cache_creation_tokens: 0,
                reasoning_tokens: usage.thoughts_token_count,
                cache_creation_5m_tokens: 0,
                cache_creation_1h_tokens: 0,
                web_search_requests: 0,
                web_fetch_requests: 0,
                reported_total_tokens: usage.total_token_count,
                cost_usd: None,
                message_id: parsed.uuid.map(String::from),
                // Forking a session copies lines under a new `sessionId` but the
                // same `uuid`, so the session id must not be part of the dedup key.
                request_id: None,
                source: Some(self.source.into()),
                provider: None,
                // The session's working directory is on every line — use it as
                // the project identifier directly (no `.project_root` sidecar).
                project: parsed.cwd.map(String::from),
            });
        }

        Ok(entries)
    }
}

impl Default for QwenParser {
    fn default() -> Self {
        Self::new()
    }
}

impl CLIParser for QwenParser {
    fn name(&self) -> &str {
        self.source
    }

    fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Representative pattern. Actual collection uses several globs via
    /// `collect_files` (new-format plus legacy layouts).
    fn file_pattern(&self) -> &str {
        "projects/*/chats/*.jsonl"
    }

    fn collect_files(&self) -> Vec<PathBuf> {
        let patterns = [
            // new format (Qwen Code ≥ 0.18)
            "projects/*/chats/*.jsonl",
            "projects/*/chats/archive/*.jsonl",
            "projects/*/subagents/*/agent-*.jsonl",
            // legacy Gemini-fork format (Qwen Code ≤ 0.17)
            "tmp/*/chats/session-*.jsonl",
            "tmp/*/chats/session-*.json",
            "tmp/*/chats/*/*.jsonl",
        ];
        super::glob_patterns_under(&self.data_dir, &patterns)
    }

    /// Qwen Code deletes subagent transcripts after 30 days by default.
    fn log_retention_days(&self) -> Option<i64> {
        Some(30)
    }

    fn parse_file(&self, path: &Path) -> Result<Vec<UsageEntry>> {
        if self.is_legacy_path(path) {
            // Legacy Gemini-fork format — reuse the Gemini reader, tagged "qwen".
            return GeminiParser::with_data_dir_source(self.data_dir.clone(), self.source)
                .parse_file(path);
        }
        match path.extension().and_then(|s| s.to_str()) {
            Some("jsonl") => self.parse_new_jsonl(path),
            _ => Ok(Vec::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("qwen_v2")
    }

    fn new_session() -> PathBuf {
        root()
            .join("projects")
            .join("g--scripts-test-qwen")
            .join("chats")
            .join("sess-new.jsonl")
    }

    // `QWEN_HOME` is process-global; splitting the default-dir and env-override
    // assertions into two `#[test]`s races because cargo runs tests in parallel
    // and each test's restore step can observe the other's `set_var`. Keep both
    // scenarios in one test so they execute serially within a single thread.
    #[test]
    fn test_parser_name_and_data_dir_with_env() {
        let saved = std::env::var("QWEN_HOME").ok();
        let saved_runtime = std::env::var("QWEN_RUNTIME_DIR").ok();

        std::env::remove_var("QWEN_HOME");
        std::env::remove_var("QWEN_RUNTIME_DIR");
        let parser = QwenParser::new();
        assert_eq!(parser.name(), "qwen");
        assert!(parser.data_dir().ends_with(".qwen"));

        std::env::set_var("QWEN_HOME", "/tmp/toktrack-qwen-env-test");
        assert_eq!(
            QwenParser::new().data_dir(),
            Path::new("/tmp/toktrack-qwen-env-test")
        );

        std::env::set_var("QWEN_RUNTIME_DIR", "/tmp/toktrack-qwen-runtime-test");
        assert_eq!(
            QwenParser::new().data_dir(),
            Path::new("/tmp/toktrack-qwen-runtime-test")
        );

        std::env::set_var("QWEN_RUNTIME_DIR", "");
        assert_eq!(
            QwenParser::new().data_dir(),
            Path::new("/tmp/toktrack-qwen-env-test")
        );

        match saved {
            Some(v) => std::env::set_var("QWEN_HOME", v),
            None => std::env::remove_var("QWEN_HOME"),
        }
        match saved_runtime {
            Some(v) => std::env::set_var("QWEN_RUNTIME_DIR", v),
            None => std::env::remove_var("QWEN_RUNTIME_DIR"),
        }
    }

    #[test]
    fn test_new_format_counts_only_assistant_usage_lines() {
        let parser = QwenParser::with_data_dir(root());
        let entries = parser.parse_file(&new_session()).unwrap();
        let ids: Vec<_> = entries
            .iter()
            .filter_map(|e| e.message_id.clone())
            .collect();
        assert_eq!(ids, vec!["a1".to_string(), "a2".to_string()]);
    }

    #[test]
    fn test_new_format_token_mapping() {
        let parser = QwenParser::with_data_dir(root());
        let entries = parser.parse_file(&new_session()).unwrap();

        let a1 = &entries[0];
        assert_eq!(a1.model, Some("glm-5.2".to_string()));
        assert_eq!(a1.input_tokens, 800);
        assert_eq!(a1.output_tokens, 400);
        assert_eq!(a1.cache_read_tokens, 200);
        assert_eq!(a1.cache_creation_tokens, 0);
        assert_eq!(a1.reasoning_tokens, 100);
        assert_eq!(a1.reported_total_tokens, Some(1500));
        assert_eq!(a1.total_tokens(), 1500);
        assert_eq!(a1.source, Some("qwen".into()));
        assert_eq!(a1.request_id, None);
        assert_eq!(a1.project.as_deref(), Some("G:\\proj"));

        let a2 = &entries[1];
        assert_eq!(a2.input_tokens, 300);
        assert_eq!(a2.output_tokens, 50);
        assert_eq!(a2.cache_read_tokens, 0);
        assert_eq!(a2.reasoning_tokens, 0);
        assert_eq!(a2.total_tokens(), 350);
    }

    #[test]
    fn test_telemetry_line_not_double_counted() {
        // sess-new.jsonl carries a `ui_telemetry` api_response line with the same
        // numbers as a1; if it were counted we'd see 3 entries, not 2.
        let parser = QwenParser::with_data_dir(root());
        let entries = parser.parse_file(&new_session()).unwrap();
        assert_eq!(entries.len(), 2);
    }

    #[test]
    fn test_collect_files_finds_new_and_legacy() {
        let parser = QwenParser::with_data_dir(root());
        let files = parser.collect_files();
        assert_eq!(files.len(), 2, "got files: {:?}", files);
        assert!(files
            .iter()
            .any(|f| f.to_string_lossy().contains("projects")));
        assert!(files.iter().any(|f| f.to_string_lossy().contains("tmp")));
    }

    #[test]
    fn test_is_legacy_path_ignores_projects_in_data_dir() {
        // Regression: a home/data dir that itself contains a `projects` component
        // must not cause a legacy `tmp/` log to be misclassified as new-format.
        // Only the segment below `data_dir` should be scanned for `projects`.
        let data_dir = PathBuf::from("/home/user/projects/.qwen");
        let parser = QwenParser::with_data_dir(data_dir.clone());

        let legacy = data_dir.join("tmp/hash1/chats/session-1.jsonl");
        assert!(
            parser.is_legacy_path(&legacy),
            "tmp/ log under a `projects`-containing data dir must stay legacy"
        );

        let new = data_dir.join("projects/slug/chats/sess.jsonl");
        assert!(
            !parser.is_legacy_path(&new),
            "projects/ log must be classified as new-format"
        );
    }

    #[test]
    fn test_parse_all_aggregates_new_and_legacy() {
        let parser = QwenParser::with_data_dir(root());
        let entries = parser.parse_all().unwrap();
        assert_eq!(entries.len(), 3);
        assert!(entries.iter().all(|e| e.source == Some("qwen".into())));
    }

    #[test]
    fn test_legacy_path_parsed_with_gemini_semantics() {
        let legacy = root()
            .join("tmp")
            .join("hash1")
            .join("chats")
            .join("session-2026-06-01T10-00-00-qwen0001.jsonl");
        let parser = QwenParser::with_data_dir(root());
        let entries = parser.parse_file(&legacy).unwrap();
        assert_eq!(entries.len(), 1);
        let e = &entries[0];
        assert_eq!(e.model, Some("qwen3-coder".to_string()));
        assert_eq!(e.input_tokens, 160);
        assert_eq!(e.cache_read_tokens, 40);
        assert_eq!(e.reported_total_tokens, Some(300));
        assert_eq!(e.project.as_deref(), Some("/work/legacy-demo"));
    }

    const MAIN_SESSION: &str = "11111111-1111-4111-8111-111111111111";

    fn relocated_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("qwen_relocated")
    }

    fn entry<'a>(entries: &'a [UsageEntry], uuid: &str) -> &'a UsageEntry {
        entries
            .iter()
            .find(|e| e.message_id.as_deref() == Some(uuid))
            .unwrap_or_else(|| panic!("no entry for {uuid}"))
    }

    fn subagent_line(model_field: &str) -> String {
        format!(
            "{{\"uuid\":\"s1\",\"sessionId\":\"S\",\"timestamp\":\"2026-12-20T10:00:00.000Z\",\
             \"type\":\"assistant\",{model_field}\"isSidechain\":true,\
             \"usageMetadata\":{{\"promptTokenCount\":10,\"candidatesTokenCount\":5,\"totalTokenCount\":15}}}}\n"
        )
    }

    /// Parse one subagent transcript with an optional sidecar next to it.
    fn parse_subagent(line: &str, sidecar: Option<&str>) -> Vec<UsageEntry> {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("projects/slug/subagents/S");
        std::fs::create_dir_all(&dir).unwrap();
        let transcript = dir.join("agent-x.jsonl");
        std::fs::write(&transcript, line).unwrap();
        if let Some(sidecar) = sidecar {
            std::fs::write(dir.join("agent-x.meta.json"), sidecar).unwrap();
        }
        QwenParser::with_data_dir(tmp.path().to_path_buf())
            .parse_file(&transcript)
            .unwrap()
    }

    #[test]
    fn test_collects_archived_sessions_and_subagents_but_not_stream_files() {
        let parser = QwenParser::with_data_dir(relocated_root());
        let root = relocated_root().join("projects").join("-work-demo");
        let mut files = parser.collect_files();
        files.sort();
        let mut expected = vec![
            root.join("chats").join(format!("{MAIN_SESSION}.jsonl")),
            root.join("chats")
                .join("22222222-2222-4222-8222-222222222222.jsonl"),
            root.join("chats")
                .join("archive")
                .join("33333333-3333-4333-8333-333333333333.jsonl"),
            root.join("subagents")
                .join(MAIN_SESSION)
                .join("agent-explore-fg.jsonl"),
            root.join("subagents")
                .join(MAIN_SESSION)
                .join("agent-general-purpose-bg.jsonl"),
        ];
        expected.sort();
        assert_eq!(files, expected);
    }

    #[test]
    fn test_parse_all_counts_archive_subagents_and_forked_copies_once() {
        let parser = QwenParser::with_data_dir(relocated_root());
        let entries = parser.parse_all().unwrap();
        let mut ids: Vec<_> = entries
            .iter()
            .filter_map(|e| e.message_id.as_deref())
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, ["arch-a1", "bg-a2", "fg-a2", "fork-a2", "main-a1"]);
        assert!(entries.iter().all(|e| e.request_id.is_none()));
    }

    #[test]
    fn test_subagent_model_comes_from_sidecar() {
        let parser = QwenParser::with_data_dir(relocated_root());
        let entries = parser.parse_all().unwrap();

        let background = entry(&entries, "bg-a2");
        assert_eq!(background.model.as_deref(), Some("qwen-meta-model"));
        assert_eq!(background.input_tokens, 400);
        assert_eq!(background.output_tokens, 40);
        assert_eq!(background.reasoning_tokens, 10);
        assert_eq!(background.cache_read_tokens, 100);
        assert_eq!(background.project.as_deref(), Some("/work/demo"));

        let foreground = entry(&entries, "fg-a2");
        assert_eq!(foreground.model.as_deref(), Some("qwen-flags-model"));
        assert_eq!(foreground.total_tokens(), 330);
    }

    #[test]
    fn test_subagent_empty_sidecar_model_falls_back_to_cli_flags() {
        let entries = parse_subagent(
            &subagent_line(""),
            Some(r#"{"model":"","persistedCliFlags":{"model":"qwen3.7-max"}}"#),
        );
        assert_eq!(entries[0].model.as_deref(), Some("qwen3.7-max"));
    }

    #[test]
    fn test_subagent_line_model_wins_over_sidecar() {
        let entries = parse_subagent(
            &subagent_line("\"model\":\"line-model\","),
            Some(r#"{"model":"meta-model"}"#),
        );
        assert_eq!(entries[0].model.as_deref(), Some("line-model"));
    }

    #[test]
    fn test_subagent_tokens_survive_missing_or_broken_sidecar() {
        for sidecar in [
            None,
            Some("{not json"),
            Some(r#"{"model":7}"#),
            Some(r#"{"persistedCliFlags":null}"#),
        ] {
            let entries = parse_subagent(&subagent_line(""), sidecar);
            assert_eq!(entries.len(), 1, "sidecar: {sidecar:?}");
            assert_eq!(entries[0].model, None, "sidecar: {sidecar:?}");
            assert_eq!(entries[0].total_tokens(), 15, "sidecar: {sidecar:?}");
        }
    }

    #[test]
    fn test_relocated_paths_are_not_legacy() {
        let parser = QwenParser::with_data_dir(PathBuf::from("/q"));
        for path in [
            "/q/projects/slug/chats/archive/a.jsonl",
            "/q/projects/slug/subagents/S/agent-x.jsonl",
        ] {
            assert!(!parser.is_legacy_path(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn test_log_retention_matches_qwen_subagent_cleanup() {
        let parser = QwenParser::with_data_dir(root());
        assert_eq!(parser.log_retention_days(), Some(30));
    }
}

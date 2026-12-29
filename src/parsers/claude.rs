//! Claude Code JSONL parser

use crate::types::{PriceModifiers, Result, Speed, UsageEntry};
use chrono::{DateTime, Utc};
use memchr::memmem::Finder;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::SystemTime;

use super::progress::{read_whole, FileState, ProgressStore};
use super::{modified_since, CLIParser, ProgressFile};

/// Claude Code JSONL line structure (assistant messages with usage)
#[derive(Deserialize)]
struct ClaudeJsonLine<'a> {
    timestamp: &'a str,
    #[serde(rename = "requestId")]
    request_id: Option<&'a str>,
    message: Option<ClaudeMessage<'a>>,
    #[serde(rename = "costUSD")]
    cost_usd: Option<f64>,
    /// Working directory of the session — used as the project identifier.
    cwd: Option<&'a str>,
}

#[derive(Deserialize)]
struct ClaudeMessage<'a> {
    model: Option<&'a str>,
    id: Option<&'a str>,
    usage: Option<ClaudeUsage<'a>>,
}

#[derive(Deserialize, Default)]
struct CacheCreationDetail {
    ephemeral_5m_input_tokens: Option<u64>,
    ephemeral_1h_input_tokens: Option<u64>,
}

#[derive(Deserialize, Default)]
struct ServerToolUse {
    web_search_requests: Option<u64>,
    web_fetch_requests: Option<u64>,
}

#[derive(Deserialize)]
struct ClaudeUsage<'a> {
    input_tokens: u64,
    output_tokens: u64,
    cache_creation_input_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    cache_creation: Option<CacheCreationDetail>,
    server_tool_use: Option<ServerToolUse>,
    /// "standard" or "fast" — fast mode bills at the provider's fast multiplier.
    #[serde(borrow)]
    speed: Option<&'a str>,
    /// "us" marks US-only inference, which bills at the provider's multiplier.
    #[serde(borrow)]
    inference_geo: Option<&'a str>,
}

/// Parser for Claude Code usage data
pub struct ClaudeCodeParser {
    data_dir: PathBuf,
}

impl ClaudeCodeParser {
    /// Create a new parser with default data directory.
    ///
    /// Honors `CLAUDE_CONFIG_DIR` (root; replaces `~/.claude`); projects live
    /// under `<root>/projects`.
    pub fn new() -> Self {
        let root = super::discovery::first_env_dir(&["CLAUDE_CONFIG_DIR"]).unwrap_or_else(|| {
            directories::BaseDirs::new()
                .map(|d| d.home_dir().join(".claude"))
                .unwrap_or_else(|| {
                    eprintln!("[toktrack] Warning: Could not determine home directory");
                    PathBuf::from(".")
                })
        });
        Self {
            data_dir: root.join("projects"),
        }
    }

    /// Create a parser with a custom data directory (for testing)
    #[allow(dead_code)] // Used in tests
    pub fn with_data_dir(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }

    /// Parse a single JSONL line (zero-copy with borrowed strings)
    fn parse_line(line: &mut [u8]) -> Option<UsageEntry> {
        if line.is_empty() {
            return None;
        }

        let data: ClaudeJsonLine = simd_json::from_slice(line).ok()?;

        let message = data.message.as_ref()?;
        let usage = message.usage.as_ref()?;

        if message.model == Some("<synthetic>") {
            return None;
        }

        let timestamp = match DateTime::parse_from_rfc3339(data.timestamp) {
            Ok(dt) => dt.with_timezone(&Utc),
            Err(_) => {
                eprintln!(
                    "[toktrack] Warning: Invalid timestamp '{}', skipping entry",
                    data.timestamp
                );
                return None;
            }
        };

        let cache_detail = usage.cache_creation.as_ref();
        let tool_use = usage.server_tool_use.as_ref();

        Some(UsageEntry {
            price_modifiers: PriceModifiers {
                speed: if usage.speed == Some("fast") {
                    Speed::Fast
                } else {
                    Speed::Standard
                },
                us_only: usage.inference_geo == Some("us"),
            },
            timestamp,
            model: message.model.map(String::from),
            input_tokens: usage.input_tokens,
            output_tokens: usage.output_tokens,
            cache_read_tokens: usage.cache_read_input_tokens.unwrap_or(0),
            cache_creation_tokens: usage.cache_creation_input_tokens.unwrap_or(0),
            reasoning_tokens: 0,
            cache_creation_5m_tokens: cache_detail
                .and_then(|d| d.ephemeral_5m_input_tokens)
                .unwrap_or(0),
            cache_creation_1h_tokens: cache_detail
                .and_then(|d| d.ephemeral_1h_input_tokens)
                .unwrap_or(0),
            web_search_requests: tool_use.and_then(|t| t.web_search_requests).unwrap_or(0),
            web_fetch_requests: tool_use.and_then(|t| t.web_fetch_requests).unwrap_or(0),
            reported_total_tokens: None,
            cost_usd: data.cost_usd,
            message_id: message.id.map(String::from),
            request_id: data.request_id.map(String::from),
            source: Some("claude".into()),
            provider: None,
            project: data.cwd.map(|cwd| project_from_cwd(cwd).to_string()),
        })
    }
}

/// Just the `cwd` of a transcript line, for finding a session's launch directory.
#[derive(Deserialize)]
struct CwdLine<'a> {
    cwd: Option<&'a str>,
}

/// Lines scanned for a parent session's launch `cwd` before giving up; real
/// transcripts record it within their first ten lines.
const LAUNCH_CWD_SCAN_LIMIT: usize = 200;

/// Project of a line's `cwd`, if it records one.
fn line_project(line: &str) -> Option<String> {
    if !line.contains("\"cwd\"") {
        return None;
    }
    let mut bytes = line.as_bytes().to_vec();
    let parsed: CwdLine = simd_json::from_slice(&mut bytes).ok()?;
    parsed.cwd.map(|cwd| project_from_cwd(cwd).to_string())
}

/// Project of the first `cwd` in a transcript: the session's launch directory.
fn launch_project(path: &Path) -> Option<String> {
    let reader = BufReader::new(File::open(path).ok()?);
    reader
        .lines()
        .take(LAUNCH_CWD_SCAN_LIMIT)
        .filter_map(std::result::Result::ok)
        .find_map(|line| line_project(&line))
}

/// Main transcript of the session a subagent or workflow-agent transcript
/// belongs to: `<project>/<sid>/subagents/...` -> `<project>/<sid>.jsonl`.
fn parent_transcript(path: &Path) -> Option<PathBuf> {
    let session_dir = path
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "subagents"))?
        .parent()?;
    let mut name = session_dir.file_name()?.to_os_string();
    name.push(".jsonl");
    Some(session_dir.with_file_name(name))
}

/// What one transcript has said so far.
#[derive(Default, Clone, Serialize, Deserialize)]
struct Transcript {
    /// `cwd` follows every `cd`, and subagents start wherever the parent
    /// currently is, so per-line attribution scatters one session across a
    /// project per subdirectory. Everything is attributed to the launch
    /// directory: the parent session's for subagent transcripts, else this
    /// transcript's own first `cwd`.
    launch: Option<String>,
    entries: Vec<UsageEntry>,
}

impl FileState for Transcript {
    fn start(path: &Path) -> Self {
        Self {
            launch: parent_transcript(path).and_then(|parent| launch_project(&parent)),
            entries: Vec::new(),
        }
    }

    /// A parent that now names a project must be the one every kept entry
    /// already has. The entries are checked too: one read before the parent had
    /// a `cwd` may carry none, even when the launch matches. Without a parent's
    /// project, what was kept stands, so a deleted parent still counts.
    fn still_holds(&self, start: &Self) -> bool {
        start.launch.is_none()
            || (self.launch == start.launch
                && self.entries.iter().all(|e| e.project == start.launch))
    }

    fn apply_line(&mut self, line: &mut Vec<u8>) {
        static USAGE_KEY: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(b"\"usage\""));

        if self.launch.is_none() {
            self.launch = std::str::from_utf8(line).ok().and_then(line_project);
        }

        // Most of a transcript is tool output. Only lines with a `usage` key
        // can become an entry, so the rest is not worth parsing.
        if USAGE_KEY.find(line).is_none() {
            return;
        }

        if let Some(mut entry) = ClaudeCodeParser::parse_line(line) {
            if self.launch.is_some() {
                entry.project.clone_from(&self.launch);
            }
            self.entries.push(entry);
        }
    }

    fn compact(&mut self) {
        self.entries = keep_fullest_copies(std::mem::take(&mut self.entries));
    }
}

/// Claude Code writes one line per content block of a response, and earlier
/// lines can carry a partial `output_tokens`. Keep the copy with the most
/// tokens, in the first copy's place.
fn keep_fullest_copies(entries: Vec<UsageEntry>) -> Vec<UsageEntry> {
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut deduped: Vec<UsageEntry> = Vec::with_capacity(entries.len());
    for entry in entries {
        match entry.dedup_hash().map(|hash| index.entry(hash)) {
            Some(Entry::Occupied(slot)) => {
                let kept = &mut deduped[*slot.get()];
                if entry.total_tokens() > kept.total_tokens() {
                    *kept = entry;
                }
            }
            Some(Entry::Vacant(slot)) => {
                slot.insert(deduped.len());
                deduped.push(entry);
            }
            None => deduped.push(entry),
        }
    }
    deduped
}

/// Map a session `cwd` to its project. Worktree sessions and `isolation:
/// worktree` subagents run in `<repo>/.claude/worktrees/<name>`, which would
/// otherwise split each worktree into its own project; fold them into `<repo>`.
fn project_from_cwd(cwd: &str) -> &str {
    let is_sep = |c: char| c == '/' || c == '\\';
    let mut start = 0;
    while let Some(rel) = cwd[start..].find(".claude") {
        let at = start + rel;
        start = at + ".claude".len();
        // `.claude` must be a whole component with a repo path before it.
        let Some(repo) = cwd[..at].strip_suffix(is_sep) else {
            continue;
        };
        let mut rest = cwd[start..].splitn(4, is_sep);
        if rest.next() == Some("")
            && rest.next() == Some("worktrees")
            && rest.next().is_some_and(|name| !name.is_empty())
            && !repo.is_empty()
        {
            return repo;
        }
    }
    cwd
}

impl Default for ClaudeCodeParser {
    fn default() -> Self {
        Self::new()
    }
}

impl CLIParser for ClaudeCodeParser {
    fn name(&self) -> &str {
        "claude-code"
    }

    fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    fn file_pattern(&self) -> &str {
        "**/*.jsonl"
    }

    /// Claude Code's default `cleanupPeriodDays`. The setting itself is not read:
    /// raising it does not bring back transcripts that are already gone. Days
    /// younger than this are not protected for users who lowered it.
    fn log_retention_days(&self) -> Option<i64> {
        Some(30)
    }

    fn parse_file(&self, path: &Path) -> Result<Vec<UsageEntry>> {
        Ok(read_whole::<Transcript>(path)?.entries)
    }

    fn parse_recent_files_with_progress(
        &self,
        since: SystemTime,
        progress: &ProgressFile,
    ) -> Result<Vec<UsageEntry>> {
        let mut recent = self.collect_files();
        recent.retain(|f| modified_since(f, since));
        let mut store = ProgressStore::<Transcript>::load(progress);
        let _ = store.read(&recent);
        let entries = store.finish().into_iter().flat_map(|t| t.entries);
        Ok(self.dedup(entries.collect()))
    }

    fn dedup(&self, entries: Vec<UsageEntry>) -> Vec<UsageEntry> {
        keep_fullest_copies(entries)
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
            .join(name)
    }

    /// Token-semantics contract test pinned to the REAL Claude Code log shape
    /// (sanitized from `~/.claude/projects`). Proves toktrack (a) tolerates fields
    /// it does not read (`web_fetch_requests`, `service_tier`, `iterations`, `speed`)
    /// and (b) extracts each token field per the v2 contract. Modern Claude logs
    /// omit top-level `costUSD`, so cost is LiteLLM-calculated → `cost_usd` is None.
    #[test]
    fn test_real_shape_claude_contract() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("claude/real-shape-session.jsonl"))
            .unwrap();

        assert_eq!(entries.len(), 1, "only the assistant line carries usage");
        let e = &entries[0];
        assert_eq!(e.model.as_deref(), Some("claude-opus-4-1-20250805"));
        assert_eq!(e.input_tokens, 6); // non-cached (Anthropic input excludes cache)
        assert_eq!(e.cache_creation_tokens, 19693);
        assert_eq!(e.cache_read_tokens, 17079);
        assert_eq!(e.output_tokens, 1075);
        assert_eq!(e.cache_creation_5m_tokens, 0);
        assert_eq!(e.cache_creation_1h_tokens, 19693);
        assert_eq!(e.web_search_requests, 2);
        assert_eq!(e.web_fetch_requests, 1); // captured though not auto-priced
        assert_eq!(e.reasoning_tokens, 0); // folded into output by Anthropic
        assert_eq!(e.reported_total_tokens, None);
        assert_eq!(e.cost_usd, None); // modern logs omit costUSD → LiteLLM-calculated
    }

    #[test]
    fn test_parse_file_reads_usage_between_other_lines() {
        let usage = |id: &str| {
            format!(
                r#"{{"timestamp":"2026-05-20T10:00:00Z","requestId":"req-{id}","cwd":"/work/sub","message":{{"id":"msg-{id}","model":"claude-opus-4-1-20250805","usage":{{"input_tokens":10,"output_tokens":7}}}}}}"#
            )
        };
        // Tool output quoting a usage object, a line that is not UTF-8, and a
        // last line without a line ending.
        let mut log = Vec::new();
        for line in [
            br#"{"type":"user","cwd":"/work/demo","message":{"content":"{\"usage\":{\"input_tokens\":1}}"}}"#.to_vec(),
            usage("a").into_bytes(),
            [&usage("bad").as_bytes()[..usage("bad").len() - 1], b",\"note\":\"\xff\"}"].concat(),
            Vec::new(),
            [usage("b").as_bytes(), b"\r"].concat(),
            br#"{"type":"user","message":{"content":"no usage key"}}"#.to_vec(),
        ] {
            log.extend(line);
            log.push(b'\n');
        }
        log.extend(usage("c").into_bytes());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.jsonl");
        std::fs::write(&path, log).unwrap();

        let entries = ClaudeCodeParser::with_data_dir(dir.path().to_path_buf())
            .parse_file(&path)
            .unwrap();

        let got: Vec<_> = entries
            .iter()
            .map(|e| (e.message_id.as_deref().unwrap(), e.project.as_deref()))
            .collect();
        let project = Some("/work/demo");
        assert_eq!(
            got,
            [("msg-a", project), ("msg-b", project), ("msg-c", project)]
        );
    }

    #[test]
    fn test_unreadable_log_does_not_stop_the_others() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("folder.jsonl")).unwrap();
        std::fs::copy(
            fixture_path("claude-sample.jsonl"),
            dir.path().join("session.jsonl"),
        )
        .unwrap();

        let entries = ClaudeCodeParser::with_data_dir(dir.path().to_path_buf())
            .parse_all()
            .unwrap();

        assert_eq!(entries.len(), 4);
    }

    #[test]
    fn test_parse_all_keeps_fullest_copy_of_a_response() {
        let line = |id: &str, output: u64| {
            format!(
                r#"{{"timestamp":"2026-05-20T10:00:00Z","requestId":"req-{id}","message":{{"id":"msg-{id}","model":"claude-opus-4-1-20250805","usage":{{"input_tokens":10,"output_tokens":{output},"cache_creation_input_tokens":11862,"cache_read_input_tokens":15555}}}}}}"#
            )
        };
        let dir = tempfile::tempdir().unwrap();
        // `a` grows while it streams and is followed by a smaller copy.
        let session = [
            line("a", 3),
            line("b", 7),
            line("a", 3),
            line("a", 619),
            line("a", 3),
        ];
        std::fs::write(dir.path().join("session.jsonl"), session.join("\n")).unwrap();

        let entries = ClaudeCodeParser::with_data_dir(dir.path().to_path_buf())
            .parse_all()
            .unwrap();

        let got: Vec<_> = entries
            .iter()
            .map(|e| (e.message_id.as_deref().unwrap(), e.output_tokens))
            .collect();
        assert_eq!(got, [("msg-a", 619), ("msg-b", 7)]);
    }

    #[test]
    fn test_parse_claude_jsonl() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("claude-sample.jsonl"))
            .unwrap();

        assert_eq!(entries.len(), 4);
    }

    #[test]
    fn test_parse_first_entry() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("claude-sample.jsonl"))
            .unwrap();

        let first = &entries[0];
        assert_eq!(first.model, Some("claude-sonnet-4-20250514".to_string()));
        assert_eq!(first.input_tokens, 100);
        assert_eq!(first.output_tokens, 50);
        assert_eq!(first.cache_creation_tokens, 10);
        assert_eq!(first.cache_read_tokens, 20);
        assert_eq!(first.message_id, Some("msg-001".to_string()));
        assert_eq!(first.request_id, Some("req-001".to_string()));
    }

    #[test]
    fn test_parse_entry_with_cost() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("claude-sample.jsonl"))
            .unwrap();

        let second = &entries[1];
        assert_eq!(second.model, Some("claude-opus-4-20250514".to_string()));
        assert_eq!(second.cost_usd, Some(0.025));
    }

    #[test]
    fn test_parse_entry_without_optional_fields() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("claude-sample.jsonl"))
            .unwrap();

        let third = &entries[2];
        assert_eq!(third.cache_creation_tokens, 0);
        assert_eq!(third.cache_read_tokens, 0);
        assert_eq!(third.message_id, None);
        assert_eq!(third.request_id, None);
    }

    #[test]
    fn test_skip_invalid_lines() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("claude-sample.jsonl"))
            .unwrap();

        assert_eq!(entries.len(), 4);
    }

    #[test]
    fn test_skip_user_messages() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("claude-sample.jsonl"))
            .unwrap();

        assert!(entries.iter().all(|e| e.input_tokens > 0));
    }

    #[test]
    fn test_dedup_hash() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("claude-sample.jsonl"))
            .unwrap();

        assert_eq!(entries[0].dedup_hash(), Some("msg-001:req-001".to_string()));

        assert_eq!(entries[2].dedup_hash(), None);
    }

    #[test]
    fn test_parser_name() {
        let parser = ClaudeCodeParser::new();
        assert_eq!(parser.name(), "claude-code");
    }

    #[test]
    fn test_parser_file_pattern() {
        let parser = ClaudeCodeParser::new();
        assert_eq!(parser.file_pattern(), "**/*.jsonl");
    }

    #[test]
    fn test_claude_config_dir_env_override() {
        let saved = std::env::var("CLAUDE_CONFIG_DIR").ok();
        std::env::set_var("CLAUDE_CONFIG_DIR", "/tmp/toktrack-claude-cfg");
        assert_eq!(
            ClaudeCodeParser::new().data_dir(),
            Path::new("/tmp/toktrack-claude-cfg/projects")
        );
        match saved {
            Some(v) => std::env::set_var("CLAUDE_CONFIG_DIR", v),
            None => std::env::remove_var("CLAUDE_CONFIG_DIR"),
        }
    }

    #[test]
    fn test_parse_nonexistent_file() {
        let parser = ClaudeCodeParser::new();
        let result = parser.parse_file(Path::new("/nonexistent/file.jsonl"));
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_empty_file() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser.parse_file(&fixture_path("empty.jsonl")).unwrap();
        assert!(entries.is_empty());
    }

    #[test]
    fn test_skip_synthetic_model() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("claude-sample.jsonl"))
            .unwrap();

        assert!(
            entries
                .iter()
                .all(|e| e.model != Some("<synthetic>".to_string())),
            "Synthetic model entries should be filtered out"
        );
    }

    #[test]
    fn test_parse_cache_ttl_tiers() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("claude-sample.jsonl"))
            .unwrap();

        let fourth = &entries[3];
        assert_eq!(fourth.cache_creation_tokens, 5000);
        assert_eq!(fourth.cache_creation_5m_tokens, 3000);
        assert_eq!(fourth.cache_creation_1h_tokens, 2000);
    }

    #[test]
    fn test_parse_web_search_requests() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("claude-sample.jsonl"))
            .unwrap();

        let fourth = &entries[3];
        assert_eq!(fourth.web_search_requests, 3);
    }

    #[test]
    fn test_no_ttl_tiers_defaults_to_zero() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let entries = parser
            .parse_file(&fixture_path("claude-sample.jsonl"))
            .unwrap();

        let first = &entries[0];
        assert_eq!(first.cache_creation_5m_tokens, 0);
        assert_eq!(first.cache_creation_1h_tokens, 0);
        assert_eq!(first.web_search_requests, 0);
    }

    #[test]
    fn test_parse_line_extracts_cwd_as_project() {
        let line = r#"{"type":"assistant","timestamp":"2026-01-15T10:00:01.500Z","cwd":"/work/demo","message":{"model":"claude-sonnet-4","id":"msg-x","usage":{"input_tokens":100,"output_tokens":50}}}"#;
        let mut bytes = line.as_bytes().to_vec();
        let entry = ClaudeCodeParser::parse_line(&mut bytes).expect("entry parsed");
        assert_eq!(entry.project.as_deref(), Some("/work/demo"));
    }

    #[test]
    fn test_parse_line_folds_worktree_cwd_into_repo_project() {
        let line = r#"{"type":"assistant","timestamp":"2026-01-15T10:00:01.500Z","cwd":"G:\\work\\demo\\.claude\\worktrees\\agent-a1b2c3","message":{"model":"claude-sonnet-4","id":"msg-w","usage":{"input_tokens":100,"output_tokens":50}}}"#;
        let mut bytes = line.as_bytes().to_vec();
        let entry = ClaudeCodeParser::parse_line(&mut bytes).expect("entry parsed");
        assert_eq!(entry.project.as_deref(), Some(r"G:\work\demo"));
    }

    // Worktree sessions and `isolation: worktree` subagents run in
    // `<repo>/.claude/worktrees/<name>`; their usage belongs to `<repo>`.
    #[test]
    fn test_project_from_cwd_folds_claude_worktrees() {
        assert_eq!(
            project_from_cwd(r"G:\work\demo\.claude\worktrees\agent-a1b2c3"),
            r"G:\work\demo"
        );
        assert_eq!(
            project_from_cwd("/work/demo/.claude/worktrees/file-library"),
            "/work/demo"
        );
        assert_eq!(
            project_from_cwd("/work/demo/.claude/worktrees/file-library/src/ui"),
            "/work/demo"
        );
        assert_eq!(
            project_from_cwd(r"G:\work\demo/.claude\worktrees/mixed"),
            r"G:\work\demo"
        );
        assert_eq!(
            project_from_cwd(r"\\server\share\demo\.claude\worktrees\x"),
            r"\\server\share\demo"
        );
        assert_eq!(
            project_from_cwd("/home/jöhn/프로젝트/.claude/worktrees/x"),
            "/home/jöhn/프로젝트"
        );
        // An earlier non-worktree `.claude` component is skipped, not matched.
        assert_eq!(
            project_from_cwd("/work/.claude/skills/demo/.claude/worktrees/x"),
            "/work/.claude/skills/demo"
        );
    }

    #[test]
    fn test_project_from_cwd_leaves_other_paths_unchanged() {
        for cwd in [
            "/work/demo",
            r"G:\work\demo",
            "/work/demo/.claude",
            "/work/demo/.claude/worktrees",
            "/work/demo/.claude/worktrees/",
            "/work/demo/my.claude/worktrees/x",
            "/work/demo/.claude/worktrees2/x",
            "/work/demo/.claude/skills/x",
            ".claude/worktrees/x",
        ] {
            assert_eq!(project_from_cwd(cwd), cwd, "{cwd}");
        }
    }

    fn usage_line(id: &str, cwd: &str) -> String {
        serde_json::json!({
            "type": "assistant",
            "timestamp": "2026-01-15T10:00:01.500Z",
            "cwd": cwd,
            "requestId": format!("req-{id}"),
            "message": {"model": "claude-sonnet-4", "id": format!("msg-{id}"),
                        "usage": {"input_tokens": 10, "output_tokens": 5}}
        })
        .to_string()
    }

    fn write_lines(path: &Path, lines: &[String]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, lines.join("\n") + "\n").unwrap();
    }

    fn projects_of(path: &Path) -> Vec<Option<String>> {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("unused"));
        let entries = parser.parse_file(path).unwrap();
        entries.into_iter().map(|e| e.project).collect()
    }

    // `cwd` follows every `cd`, so per-line attribution splits one session
    // across a row per subdirectory. The session's launch directory wins.
    #[test]
    fn test_main_session_uses_launch_cwd_for_every_entry() {
        let temp = tempfile::tempdir().unwrap();
        let main = temp.path().join("proj").join("sess.jsonl");
        write_lines(
            &main,
            &[
                r#"{"type":"permission-mode","permissionMode":"default"}"#.to_string(),
                usage_line("a", "/work/demo"),
                usage_line("b", "/work/demo/sub"),
                usage_line("c", "/work/demo/sub/deeper"),
            ],
        );

        assert_eq!(projects_of(&main), vec![Some("/work/demo".into()); 3]);
    }

    // Subagents start in the parent's *current* cwd, not its launch dir.
    #[test]
    fn test_subagent_inherits_parent_session_launch_cwd() {
        let temp = tempfile::tempdir().unwrap();
        let proj = temp.path().join("proj");
        write_lines(
            &proj.join("sess.jsonl"),
            &[
                r#"{"type":"mode","mode":"normal"}"#.to_string(),
                r#"{"type":"user","cwd":"/work/demo","message":{"role":"user","content":"hi"}}"#
                    .to_string(),
                usage_line("p", "/work/demo/sub"),
            ],
        );
        let agent = proj.join("sess").join("subagents").join("agent-x.jsonl");
        write_lines(&agent, &[usage_line("s1", "/work/demo/sub")]);
        let workflow_agent = proj
            .join("sess")
            .join("subagents")
            .join("workflows")
            .join("wf_1")
            .join("agent-y.jsonl");
        write_lines(&workflow_agent, &[usage_line("s2", "/work/demo/other")]);

        assert_eq!(projects_of(&agent), vec![Some("/work/demo".into())]);
        assert_eq!(
            projects_of(&workflow_agent),
            vec![Some("/work/demo".into())]
        );
    }

    #[test]
    fn test_subagent_without_parent_transcript_uses_own_first_cwd() {
        let temp = tempfile::tempdir().unwrap();
        let agent = temp
            .path()
            .join("proj")
            .join("sess")
            .join("subagents")
            .join("agent-x.jsonl");
        write_lines(
            &agent,
            &[
                usage_line("a", "/work/demo/sub"),
                usage_line("b", "/work/demo"),
            ],
        );

        assert_eq!(projects_of(&agent), vec![Some("/work/demo/sub".into()); 2]);
    }

    #[test]
    fn test_subagent_of_worktree_session_folds_to_repo() {
        let temp = tempfile::tempdir().unwrap();
        let proj = temp.path().join("proj");
        write_lines(
            &proj.join("sess.jsonl"),
            &[usage_line("p", "/work/demo/.claude/worktrees/feature")],
        );
        let agent = proj.join("sess").join("subagents").join("agent-x.jsonl");
        write_lines(
            &agent,
            &[usage_line("s", "/work/demo/.claude/worktrees/feature/src")],
        );

        assert_eq!(projects_of(&agent), vec![Some("/work/demo".into())]);
    }

    #[test]
    fn test_parse_line_without_cwd_has_no_project() {
        let line = r#"{"type":"assistant","timestamp":"2026-01-15T10:00:01.500Z","message":{"model":"claude-sonnet-4","id":"msg-y","usage":{"input_tokens":100,"output_tokens":50}}}"#;
        let mut bytes = line.as_bytes().to_vec();
        let entry = ClaudeCodeParser::parse_line(&mut bytes).expect("entry parsed");
        assert_eq!(entry.project, None);
    }

    /// Upstream schema canary. Claude Code has added fields to `usage` more than
    /// once (`speed`, `output_tokens_details`, `iterations`), and serde drops
    /// what it does not know, so drift is silent. This mirror declares every
    /// field we have seen and rejects anything else, over the fixture always and
    /// over the newest real session files when this machine has them.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)] // Fields exist to declare the accepted schema, not to be read
    struct KnownUsage {
        input_tokens: Option<u64>,
        output_tokens: Option<u64>,
        cache_creation_input_tokens: Option<u64>,
        cache_read_input_tokens: Option<u64>,
        cache_creation: Option<KnownCacheCreation>,
        output_tokens_details: Option<KnownOutputTokensDetails>,
        server_tool_use: Option<KnownServerToolUse>,
        service_tier: Option<serde_json::Value>,
        speed: Option<serde_json::Value>,
        inference_geo: Option<serde_json::Value>,
        /// Per-request breakdown of the same counters; drift inside it does not
        /// change what we bill, so it stays opaque.
        iterations: Option<serde_json::Value>,
        /// Observed only as `null` so far; does not change token counts.
        fallback_credit: Option<serde_json::Value>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)] // Fields exist to declare the accepted schema, not to be read
    struct KnownCacheCreation {
        ephemeral_5m_input_tokens: Option<u64>,
        ephemeral_1h_input_tokens: Option<u64>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)] // Fields exist to declare the accepted schema, not to be read
    struct KnownOutputTokensDetails {
        thinking_tokens: Option<u64>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)] // Fields exist to declare the accepted schema, not to be read
    struct KnownServerToolUse {
        web_search_requests: Option<u64>,
        web_fetch_requests: Option<u64>,
    }

    /// Newest `count` session files on this machine, empty when Claude Code has
    /// never run here (CI).
    fn recent_local_sessions(count: usize) -> Vec<PathBuf> {
        let Some(dir) = directories::BaseDirs::new().map(|d| d.home_dir().join(".claude")) else {
            return Vec::new();
        };
        // Same recursion as `file_pattern`: subagent transcripts nest deeper.
        let pattern = dir.join("projects").join("**").join("*.jsonl");
        let Ok(paths) = glob::glob(&pattern.to_string_lossy()) else {
            return Vec::new();
        };
        let mut files: Vec<(std::time::SystemTime, PathBuf)> = paths
            .filter_map(|p| p.ok())
            .filter_map(|p| {
                let mtime = p.metadata().and_then(|m| m.modified()).ok()?;
                Some((mtime, p))
            })
            .collect();
        files.sort_by_key(|(mtime, _)| std::cmp::Reverse(*mtime));
        files.into_iter().take(count).map(|(_, p)| p).collect()
    }

    /// Session files reach hundreds of MB, so stream and cap instead of reading
    /// the whole file: drift shows up in the first lines just as well.
    const CANARY_LINE_LIMIT: usize = 2_000;

    fn assert_usage_shape_known(path: &Path) {
        let file = File::open(path).unwrap();
        for (i, line) in BufReader::new(file)
            .lines()
            .take(CANARY_LINE_LIMIT)
            .enumerate()
        {
            let Ok(line) = line else { continue };
            if !line.contains("\"usage\"") {
                continue;
            }
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
                continue;
            };
            let Some(usage) = value.get("message").and_then(|m| m.get("usage")) else {
                continue;
            };
            if let Err(e) = serde_json::from_value::<KnownUsage>(usage.clone()) {
                panic!(
                    "Claude usage schema drifted at {}:{} — {}. Decide whether the new field \
                     affects cost, then add it here (and to ClaudeUsage if it does).",
                    path.display(),
                    i + 1,
                    e
                );
            }
        }
    }

    #[test]
    fn test_claude_usage_schema_has_no_unknown_fields() {
        assert_usage_shape_known(&fixture_path("claude/real-shape-session.jsonl"));
        for path in recent_local_sessions(5) {
            assert_usage_shape_known(&path);
        }
    }

    #[test]
    fn test_claude_parses_fast_speed() {
        let line = r#"{"type":"assistant","timestamp":"2026-08-18T10:00:00.000Z","message":{"model":"claude-opus-5","id":"msg-fast","usage":{"input_tokens":10,"output_tokens":5,"speed":"fast"}}}"#;
        let mut bytes = line.as_bytes().to_vec();

        let entry = ClaudeCodeParser::parse_line(&mut bytes).unwrap();

        assert_eq!(
            entry.price_modifiers.speed,
            Speed::Fast,
            "speed=fast must mark the entry"
        );
    }

    #[test]
    fn test_claude_standard_speed_is_not_fast() {
        let line = r#"{"type":"assistant","timestamp":"2026-08-18T10:00:00.000Z","message":{"model":"claude-opus-5","id":"msg-std","usage":{"input_tokens":10,"output_tokens":5,"speed":"standard"}}}"#;
        let mut bytes = line.as_bytes().to_vec();

        let entry = ClaudeCodeParser::parse_line(&mut bytes).unwrap();

        assert_eq!(entry.price_modifiers.speed, Speed::Standard);
    }

    #[test]
    fn test_claude_parses_us_only_inference() {
        for (geo, us_only) in [
            (r#","inference_geo":"us""#, true),
            (r#","inference_geo":"global""#, false),
            (r#","inference_geo":"not_available""#, false),
            (r#","inference_geo":null"#, false),
            ("", false),
        ] {
            let line = format!(
                r#"{{"type":"assistant","timestamp":"2026-08-18T10:00:00.000Z","message":{{"model":"claude-opus-5","id":"msg-geo","usage":{{"input_tokens":10,"output_tokens":5{geo}}}}}}}"#
            );
            let entry = ClaudeCodeParser::parse_line(&mut line.into_bytes()).unwrap();

            let expected = PriceModifiers {
                speed: Speed::Standard,
                us_only,
            };
            assert_eq!(entry.price_modifiers, expected, "{geo}");
        }
    }

    #[test]
    fn test_claude_parses_fast_us_only_request() {
        let line = r#"{"type":"assistant","timestamp":"2026-08-18T10:00:00.000Z","message":{"model":"claude-opus-5","id":"msg-fast-us","usage":{"input_tokens":10,"output_tokens":5,"speed":"fast","inference_geo":"us"}}}"#;
        let mut bytes = line.as_bytes().to_vec();

        let entry = ClaudeCodeParser::parse_line(&mut bytes).unwrap();

        let expected = PriceModifiers {
            speed: Speed::Fast,
            us_only: true,
        };
        assert_eq!(entry.price_modifiers, expected);
    }
}

//! Parser traits and implementations for AI CLI tools

mod antigravity;
mod claude;
mod cline;
mod codex;
mod copilot;
pub mod discovery;
mod gemini;
mod grok;
mod omp;
mod opencode;
mod pi_agent;
mod progress;
mod qwen;

pub use antigravity::AntigravityParser;
pub use claude::ClaudeCodeParser;
pub use cline::ClineParser;
pub use codex::{CodexParser, ARCHIVED_SESSIONS_DIR, SESSIONS_DIR};
pub use copilot::CopilotParser;
pub use gemini::GeminiParser;
pub use grok::GrokParser;
pub use omp::OmpParser;
pub use opencode::OpenCodeParser;
pub use pi_agent::PiAgentParser;
pub use progress::ProgressFile;
pub use qwen::QwenParser;

use crate::types::{Result, UsageEntry};
use rayon::prelude::*;
use std::collections::HashSet;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Collect files matching `pattern` under `dir`.
///
/// The directory is glob-escaped so a path containing `*`, `?`, `[` or `]` is
/// matched literally. Without that, such a path resolves to no matches at all
/// and every session under it silently disappears from the totals.
fn glob_under(dir: &Path, pattern: &str) -> Vec<PathBuf> {
    let escaped = PathBuf::from(glob::Pattern::escape(&dir.to_string_lossy()));
    glob::glob(&escaped.join(pattern).to_string_lossy())
        .map(|paths| paths.filter_map(std::result::Result::ok).collect())
        .unwrap_or_default()
}

/// Collect files matching several patterns under `dir`, in pattern order and
/// without repeating a path that more than one pattern matches.
pub(super) fn glob_patterns_under(dir: &Path, patterns: &[&str]) -> Vec<PathBuf> {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut out = Vec::new();
    for pattern in patterns {
        for path in glob_under(dir, pattern) {
            if seen.insert(path.clone()) {
                out.push(path);
            }
        }
    }
    out
}

/// Read buffer for JSONL logs, which run to gigabytes: the default 8 KiB would
/// spend more time in `read` calls than in parsing.
pub(super) const LOG_BUFFER_SIZE: usize = 256 * 1024;

/// What [`read_line`] took from the input.
pub(super) struct ReadLine {
    /// Bytes consumed, the line ending included.
    pub len: u64,
    /// False only for a last line that has no line ending.
    pub ended: bool,
}

/// Read the next line into `line`, replacing its contents and leaving out the
/// line ending. Returns None at the end of the input. Unlike `BufRead::lines`,
/// it reuses the buffer and does not require UTF-8, which the JSON parser checks.
pub(super) fn read_line(
    reader: &mut impl BufRead,
    line: &mut Vec<u8>,
) -> io::Result<Option<ReadLine>> {
    line.clear();
    let len = reader.read_until(b'\n', line)? as u64;
    if len == 0 {
        return Ok(None);
    }
    let ended = line.last() == Some(&b'\n');
    if ended {
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
    }
    Ok(Some(ReadLine { len, ended }))
}

/// The warm window's mtime filter. A file whose mtime cannot be read is
/// included, the safe direction.
pub(super) fn modified_since(path: &Path, since: SystemTime) -> bool {
    path.metadata()
        .and_then(|m| m.modified())
        .map(|mtime| mtime >= since)
        .unwrap_or(true)
}

/// Deduplicate by `UsageEntry::dedup_hash`; the first copy wins.
pub(crate) fn dedup_entries(entries: Vec<UsageEntry>) -> Vec<UsageEntry> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut deduped: Vec<UsageEntry> = Vec::with_capacity(entries.len());
    for entry in entries {
        if let Some(hash) = entry.dedup_hash() {
            if seen.insert(hash) {
                deduped.push(entry);
            }
        } else {
            deduped.push(entry);
        }
    }
    deduped
}

/// Trait for parsing usage data from AI CLI tools
pub trait CLIParser: Send + Sync {
    /// Parser name (e.g., "claude-code")
    #[allow(dead_code)] // Part of trait API, used in tests
    fn name(&self) -> &str;

    /// Data directory to scan for usage files
    fn data_dir(&self) -> &Path;

    /// Glob pattern for finding usage files (e.g., "**/*.jsonl")
    fn file_pattern(&self) -> &str;

    /// Parse a single file and return usage entries
    fn parse_file(&self, path: &Path) -> Result<Vec<UsageEntry>>;

    /// Whether this source rewrites earlier-dated entries when later data
    /// arrives — Copilot reconciles a session's cumulative shutdown totals back
    /// onto earlier message timestamps. The warm path relies on this: a recent
    /// file from such a source may carry entries for days before the warm
    /// window, and those days must be recomputed from the complete file set
    /// rather than filtered out (dropping them) or recomputed from recent files
    /// alone (losing that day's other, non-recent sessions).
    fn retroactive_reconciliation(&self) -> bool {
        false
    }

    /// Age in days from which a source's logs can no longer be assumed complete,
    /// because the tool deletes them by default or users commonly prune them.
    /// The cache must not replace a day at least this old with a smaller
    /// recomputed one.
    fn log_retention_days(&self) -> Option<i64> {
        None
    }

    /// Parse all files in parallel using rayon, with deduplication
    fn parse_all(&self) -> Result<Vec<UsageEntry>> {
        let files = self.collect_files();
        Self::parse_and_dedup(self, &files)
    }

    /// Parse only files modified since `since`, with deduplication.
    /// Falls back to including files whose mtime cannot be read.
    fn parse_recent_files(&self, since: SystemTime) -> Result<Vec<UsageEntry>> {
        let all_files = self.collect_files();
        let recent: Vec<PathBuf> = all_files
            .into_iter()
            .filter(|f| modified_since(f, since))
            .collect();
        Self::parse_and_dedup(self, &recent)
    }

    /// [`Self::parse_recent_files`] for a source whose logs are append-only:
    /// `progress` records how far each file was read, so a later run reads only
    /// what was added. The result is the same. Other sources ignore `progress`.
    fn parse_recent_files_with_progress(
        &self,
        since: SystemTime,
        _progress: &ProgressFile,
    ) -> Result<Vec<UsageEntry>> {
        self.parse_recent_files(since)
    }

    /// Collect all files matching the glob pattern
    fn collect_files(&self) -> Vec<PathBuf> {
        glob_under(self.data_dir(), self.file_pattern())
    }

    /// Parse files in parallel and deduplicate
    fn parse_and_dedup(&self, files: &[PathBuf]) -> Result<Vec<UsageEntry>> {
        let all_entries: Vec<UsageEntry> = files
            .par_iter()
            .flat_map(|f| match self.parse_file(f) {
                Ok(entries) => entries,
                Err(e) => {
                    eprintln!("[toktrack] Warning: Failed to parse {:?}: {}", f, e);
                    Vec::new()
                }
            })
            .collect();

        Ok(self.dedup(all_entries))
    }

    /// Drop repeated copies of the same usage.
    fn dedup(&self, entries: Vec<UsageEntry>) -> Vec<UsageEntry> {
        dedup_entries(entries)
    }
}

/// A concrete source of usage data backed by one parser.
///
/// The parser kind identifies the log format (for example, `codex`), while the
/// source id identifies one concrete location that uses that format (for
/// example, `codex` locally or `codex@devbox` for a future remote snapshot).
pub struct SourceInstance {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub parser: Box<dyn CLIParser>,
    /// True when this run is reading an incomplete or out-of-date snapshot
    /// (for example after a failed remote sync), so the cache must keep its
    /// previous `updated_at` watermark.
    pub stale: bool,
}

impl SourceInstance {
    /// Create a source instance with explicit identity metadata.
    #[allow(dead_code)] // Used by tests and future remote-source registration.
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        kind: impl Into<String>,
        parser: Box<dyn CLIParser>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind: kind.into(),
            parser,
            stale: false,
        }
    }

    /// Create the default local source for a parser.
    pub fn local(parser: Box<dyn CLIParser>) -> Self {
        let kind = parser.name().to_string();
        Self {
            id: kind.clone(),
            label: kind.clone(),
            kind,
            parser,
            stale: false,
        }
    }

    /// Mark whether this source's underlying snapshot is stale for this run.
    pub fn with_stale(mut self, stale: bool) -> Self {
        self.stale = stale;
        self
    }
}

/// Registry of available usage sources
pub struct ParserRegistry {
    sources: Vec<SourceInstance>,
}

impl ParserRegistry {
    /// Create a new registry with default parsers
    pub fn new() -> Self {
        Self {
            sources: vec![
                SourceInstance::local(Box::new(ClaudeCodeParser::new())),
                SourceInstance::local(Box::new(CopilotParser::new())),
                SourceInstance::local(Box::new(CodexParser::new())),
                SourceInstance::local(Box::new(GeminiParser::new())),
                SourceInstance::local(Box::new(QwenParser::new())),
                SourceInstance::local(Box::new(OpenCodeParser::new())),
                SourceInstance::local(Box::new(PiAgentParser::new())),
                SourceInstance::local(Box::new(AntigravityParser::new())),
                SourceInstance::local(Box::new(GrokParser::new())),
                SourceInstance::local(Box::new(ClineParser::new())),
                SourceInstance::local(Box::new(OmpParser::new())),
            ],
        }
    }

    /// Create a registry from explicit source instances.
    #[allow(dead_code)] // Used by tests and future remote-source configuration.
    pub fn with_sources(sources: Vec<SourceInstance>) -> Self {
        Self { sources }
    }

    /// Create the default registry and append extra source instances.
    pub fn with_extra_sources(mut extra_sources: Vec<SourceInstance>) -> Self {
        let mut registry = Self::new();
        registry.sources.append(&mut extra_sources);
        registry
    }

    /// Get all registered source instances
    pub fn sources(&self) -> &[SourceInstance] {
        &self.sources
    }

    /// Find a parser by source id.
    #[allow(dead_code)] // Used in tests and future features
    pub fn get(&self, id: &str) -> Option<&dyn CLIParser> {
        self.get_source(id).map(|source| source.parser.as_ref())
    }

    /// Find a source instance by id.
    #[allow(dead_code)] // Used in tests and future features
    pub fn get_source(&self, id: &str) -> Option<&SourceInstance> {
        self.sources.iter().find(|source| source.id == id)
    }
}

impl Default for ParserRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_line_strips_endings_and_reuses_the_buffer() {
        let mut input: &[u8] = b"first line\r\n\n\xff\nlast";
        let mut line = Vec::new();
        let mut lines = Vec::new();
        while let Some(read) = read_line(&mut input, &mut line).unwrap() {
            lines.push((line.clone(), read.len, read.ended));
        }
        let expected: [(&[u8], u64, bool); 4] = [
            (b"first line", 12, true),
            (b"", 1, true),
            (b"\xff", 2, true),
            (b"last", 4, false),
        ];
        assert_eq!(
            lines,
            expected.map(|(line, len, ended)| (line.to_vec(), len, ended))
        );
    }

    #[test]
    fn test_registry_default_parsers() {
        let registry = ParserRegistry::new();
        assert_eq!(registry.sources().len(), 11);
        assert!(registry.get("claude-code").is_some());
        assert!(registry.get("copilot").is_some());
        assert!(registry.get("codex").is_some());
        assert!(registry.get("gemini").is_some());
        assert!(registry.get("qwen").is_some());
        assert!(registry.get("opencode").is_some());
        assert!(registry.get("pi-agent").is_some());
        assert!(registry.get("antigravity").is_some());
        assert!(registry.get("grok").is_some());
        assert!(registry.get("cline").is_some());
        assert!(registry.get("omp").is_some());
    }

    #[test]
    fn test_local_source_uses_parser_name_as_identity() {
        let source = SourceInstance::local(Box::new(CodexParser::with_data_dir(PathBuf::from(
            "tests/fixtures/codex",
        ))));

        assert_eq!(source.id, "codex");
        assert_eq!(source.label, "codex");
        assert_eq!(source.kind, "codex");
        assert_eq!(source.parser.name(), "codex");
    }

    #[test]
    fn test_registry_accepts_multiple_sources_for_same_parser_kind() {
        let registry = ParserRegistry::with_sources(vec![
            SourceInstance::new(
                "codex",
                "codex",
                "codex",
                Box::new(CodexParser::with_data_dir(PathBuf::from(
                    "tests/fixtures/codex",
                ))),
            ),
            SourceInstance::new(
                "codex@testbox",
                "codex (testbox)",
                "codex",
                Box::new(CodexParser::with_data_dir(PathBuf::from(
                    "tests/fixtures/codex",
                ))),
            ),
        ]);

        assert_eq!(registry.sources().len(), 2);
        assert_eq!(registry.get("codex").unwrap().name(), "codex");
        assert_eq!(registry.get("codex@testbox").unwrap().name(), "codex");
        assert_eq!(
            registry.get_source("codex@testbox").unwrap().id,
            "codex@testbox"
        );
    }

    #[test]
    fn test_registry_appends_extra_sources_after_defaults() {
        let registry = ParserRegistry::with_extra_sources(vec![SourceInstance::new(
            "codex@testbox",
            "codex (testbox)",
            "codex",
            Box::new(CodexParser::with_data_dir(PathBuf::from(
                "tests/fixtures/codex",
            ))),
        )]);

        assert_eq!(registry.sources().len(), 12);
        assert_eq!(registry.sources()[11].id, "codex@testbox");
    }

    #[test]
    fn test_registry_get_unknown() {
        let registry = ParserRegistry::new();
        assert!(registry.get("unknown-parser").is_none());
    }

    #[test]
    fn test_parse_all_empty_directory() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures/nonexistent"));
        let result = parser.parse_all().unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_all_fixtures_directory() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let result = parser.parse_all().unwrap();
        assert!(!result.is_empty());
        assert_eq!(result.len(), 7);
    }

    #[test]
    fn test_parse_all_multiple_files() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures/multi"));
        let result = parser.parse_all().unwrap();
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn test_parse_all_with_empty_file() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let result = parser.parse_all().unwrap();
        assert_eq!(result.len(), 7);
    }

    #[test]
    fn test_parse_recent_files_includes_all_recent() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let since = std::time::UNIX_EPOCH;
        let result = parser.parse_recent_files(since).unwrap();
        assert_eq!(result.len(), 7);
    }

    #[test]
    fn test_parse_recent_files_filters_old() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let since = SystemTime::now() + std::time::Duration::from_secs(3600);
        let result = parser.parse_recent_files(since).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_recent_files_empty_directory() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures/nonexistent"));
        let since = std::time::UNIX_EPOCH;
        let result = parser.parse_recent_files(since).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_collect_files() {
        let parser = ClaudeCodeParser::with_data_dir(PathBuf::from("tests/fixtures"));
        let files = parser.collect_files();
        // Every `**/*.jsonl` under tests/fixtures, all sources included.
        assert_eq!(files.len(), 40);
    }
    // A data directory whose name contains glob metacharacters must still be
    // matched literally. Otherwise the glob resolves to nothing and every
    // session under it disappears from the totals with no error.

    #[test]
    fn test_default_collect_files_escapes_glob_metacharacters_in_data_dir() {
        let temp = tempfile::tempdir().unwrap();
        let data_dir = temp.path().join("pro[ject]s");
        std::fs::create_dir_all(data_dir.join("nested")).unwrap();
        let file = data_dir.join("nested").join("session.jsonl");
        std::fs::write(&file, "{}\n").unwrap();

        let collected = ClaudeCodeParser::with_data_dir(data_dir).collect_files();

        assert_eq!(collected, vec![file]);
    }

    #[test]
    fn test_pattern_collect_files_escapes_glob_metacharacters_in_data_dir() {
        let temp = tempfile::tempdir().unwrap();
        let data_dir = temp.path().join("tmp[1]");
        let chats = data_dir.join("project").join("chats");
        std::fs::create_dir_all(&chats).unwrap();
        let file = chats.join("session-20260920-abcdefgh.jsonl");
        std::fs::write(&file, "{}\n").unwrap();

        let collected = GeminiParser::with_data_dir(data_dir).collect_files();

        assert_eq!(collected, vec![file]);
    }

    #[test]
    fn test_codex_collect_files_escapes_glob_metacharacters_in_data_dir() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("co[dex]");
        let sessions = root.join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        std::fs::create_dir_all(root.join("archived_sessions")).unwrap();
        let active = sessions.join("active.jsonl");
        std::fs::write(&active, "{}\n").unwrap();
        let archived = root.join("archived_sessions").join("archived.jsonl");
        std::fs::write(&archived, "{}\n").unwrap();

        let mut collected = CodexParser::with_data_dir(sessions).collect_files();
        collected.sort();
        let mut expected = vec![active, archived];
        expected.sort();

        assert_eq!(collected, expected);
    }
}

//! omp (oh-my-pi) JSONL parser
//!
//! omp began as a PI Agent fork and kept its session tree format, but its files
//! need different handling, so it is a separate source:
//!
//! ```text
//! <sessions>/<project>/<timestamp>_<id>.jsonl            main session
//! <sessions>/<project>/<timestamp>_<id>/<agent>.jsonl    subagents and advisors, at any depth
//! ```
//!
//! # What counts
//!
//! - `message` entries with role `assistant`, one per API call. As with PI
//!   Agent, abandoned branches are counted too: they were billed.
//! - `model_usage` entries: calls outside the conversation, such as titles, job
//!   captions, and turns removed from the transcript. Their usage appears
//!   nowhere else.
//!
//! A `task` tool result also carries usage, but that is a rollup of a subagent
//! that has a file of its own, so it is not read.
//!
//! # Deduplication
//!
//! Forks and branches copy their parent's history into a new session file. The
//! copies keep their entry `id` while the session id changes, so `request_id`
//! stays empty: with a session id in the dedup hash, every copy would count
//! again. Entry ids are short, but the hash then also covers model and tokens.
//!
//! `/tan` forks into `<session>/<name>.jsonl` and sets the copied costs to zero,
//! so of several copies the one with the highest cost is kept.
//!
//! # Imported sessions
//!
//! `omp --from-claude` and `--from-agy` convert another tool's session, with
//! its token counts, into a new omp session. That usage is already counted from
//! the original logs, so entries with an importer's id prefix are skipped.
//! Codex imports carry no usage.
//!
//! # Token nesting
//!
//! `usage.output` **includes** `reasoningTokens`: `totalTokens` equals
//! `input + output + cacheRead + cacheWrite` with or without reasoning.

use crate::types::{Result, ToktrackError, UsageEntry};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use super::CLIParser;

/// Directories inside a session that omp's own reader never enters: `local`
/// holds files staged by agents, sometimes whole checkouts.
const SKIPPED_DIRS: [&str; 2] = ["local", "node_modules"];
/// Prefix of the directories `omp gc --compress` puts temporary copies in.
const SCRATCH_DIR_PREFIX: &str = ".omp-gc-compress-";
/// Prefixes of the entry ids omp gives to messages imported from Claude Code
/// and Antigravity. Its own ids are hexadecimal. The `foreign_session_import`
/// line can't be used instead: a rewind into the imported part drops it.
const IMPORTED_ID_PREFIXES: [&str; 2] = ["claude-", "agy-"];

/// One line of a session file. `message` lines nest the call, `model_usage`
/// lines carry the same fields at the top level.
#[derive(Deserialize)]
struct OmpLine<'a> {
    #[serde(rename = "type")]
    line_type: &'a str,
    id: Option<&'a str>,
    timestamp: Option<&'a str>,
    /// Working directory, on the `session` line. Used as the project.
    cwd: Option<&'a str>,
    message: Option<OmpMessage<'a>>,
    model: Option<&'a str>,
    provider: Option<&'a str>,
    usage: Option<OmpUsage>,
}

#[derive(Deserialize)]
struct OmpMessage<'a> {
    role: Option<&'a str>,
    model: Option<&'a str>,
    provider: Option<&'a str>,
    usage: Option<OmpUsage>,
}

#[derive(Deserialize)]
struct OmpUsage {
    #[serde(default)]
    input: u64,
    #[serde(default)]
    output: u64,
    #[serde(rename = "cacheRead", default)]
    cache_read: u64,
    #[serde(rename = "cacheWrite", default)]
    cache_write: u64,
    #[serde(rename = "reasoningTokens", default)]
    reasoning: u64,
    /// Cache writes by lifetime. Part of `cacheWrite`.
    cttl: Option<OmpCacheTtl>,
    cost: Option<OmpCost>,
}

#[derive(Deserialize)]
struct OmpCacheTtl {
    #[serde(rename = "ephemeral5m", default)]
    five_minutes: u64,
    #[serde(rename = "ephemeral1h", default)]
    one_hour: u64,
}

#[derive(Deserialize)]
struct OmpCost {
    total: Option<f64>,
}

/// Parser for omp usage data
pub struct OmpParser {
    /// Sessions of the default profile.
    data_dir: PathBuf,
    /// Directories with one subdirectory per named profile, and the path from
    /// each of those to its sessions.
    profiles: Vec<(PathBuf, PathBuf)>,
}

impl OmpParser {
    /// Create a new parser with the default data directory (~/.omp/agent/sessions/).
    ///
    /// Honors `PI_CONFIG_DIR` (replaces `.omp`) and, except on Windows,
    /// `XDG_DATA_HOME` once omp's data has been moved there. omp also has
    /// `PI_CODING_AGENT_DIR`, but PI Agent reads the same variable, so it does
    /// not say whose sessions the directory holds.
    pub fn new() -> Self {
        let Some(base) = directories::BaseDirs::new() else {
            eprintln!("[toktrack] Warning: Could not determine home directory");
            return Self::with_data_dir(PathBuf::from("."));
        };
        let config_dir = super::discovery::first_env_dir(&["PI_CONFIG_DIR"])
            .unwrap_or_else(|| PathBuf::from(".omp"));
        let xdg_data_home = if cfg!(windows) {
            None
        } else {
            super::discovery::first_env_dir(&["XDG_DATA_HOME"])
        };
        Self::with_roots(
            &base.home_dir().join(config_dir),
            xdg_data_home.map(|dir| dir.join("omp")).as_deref(),
        )
    }

    /// Create a parser from omp's config root and its XDG data directory. Like
    /// omp, prefers the latter if it exists. Profiles choose for themselves, so
    /// they are looked up in both.
    fn with_roots(config_root: &Path, xdg_root: Option<&Path>) -> Self {
        let xdg_root = xdg_root.filter(|dir| dir.exists());
        let sessions = PathBuf::from("sessions");
        let agent_sessions = Path::new("agent").join("sessions");

        let mut profiles = vec![(config_root.join("profiles"), agent_sessions.clone())];
        if let Some(root) = xdg_root {
            profiles.push((root.join("profiles"), sessions.clone()));
        }
        Self {
            data_dir: match xdg_root {
                Some(root) => root.join(sessions),
                None => config_root.join(agent_sessions),
            },
            profiles,
        }
    }

    /// Create a parser with a custom sessions directory (for testing)
    #[allow(dead_code)]
    pub fn with_data_dir(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            profiles: Vec::new(),
        }
    }
}

impl Default for OmpParser {
    fn default() -> Self {
        Self::new()
    }
}

/// Subdirectories of `dir`, without following links.
fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect()
}

/// Session files under `root`. Walked by hand because a glob would descend into
/// [`SKIPPED_DIRS`], which can hold thousands of files and link cycles.
fn session_files(root: PathBuf) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![root];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_file() {
                if path
                    .extension()
                    .is_some_and(|extension| extension == "jsonl")
                {
                    files.push(path);
                }
            } else if kind.is_dir() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if !SKIPPED_DIRS.contains(&name.as_ref()) && !name.starts_with(SCRATCH_DIR_PREFIX) {
                    pending.push(path);
                }
            }
        }
    }
    files.sort();
    files
}

/// Turn a line into a usage entry, or None if it records no billed call.
fn usage_entry(line: OmpLine, project: Option<&str>) -> Option<UsageEntry> {
    let (model, provider, usage) = match line.line_type {
        "message" => {
            let message = line.message?;
            if message.role != Some("assistant") {
                return None;
            }
            (message.model, message.provider, message.usage?)
        }
        "model_usage" => (line.model, line.provider, line.usage?),
        _ => return None,
    };
    // Without an id, copies in forks could not be told apart from new calls.
    let id = line.id.filter(|id| !id.is_empty())?;
    if IMPORTED_ID_PREFIXES
        .iter()
        .any(|prefix| id.starts_with(prefix))
    {
        return None;
    }
    let timestamp = DateTime::parse_from_rfc3339(line.timestamp?).ok()?;

    let cost = usage.cost.and_then(|cost| cost.total);
    let used = usage.input > 0
        || usage.output > 0
        || usage.cache_read > 0
        || usage.cache_write > 0
        || cost.is_some_and(|cost| cost > 0.0);
    // Failed and cancelled requests are recorded with zeros.
    if !used {
        return None;
    }

    let reasoning = usage.reasoning.min(usage.output);
    let (cache_5m, cache_1h) = usage
        .cttl
        .map_or((0, 0), |ttl| (ttl.five_minutes, ttl.one_hour));
    Some(UsageEntry {
        price_modifiers: Default::default(),
        timestamp: timestamp.with_timezone(&Utc),
        model: model.map(String::from),
        input_tokens: usage.input,
        output_tokens: usage.output.saturating_sub(reasoning),
        cache_read_tokens: usage.cache_read,
        cache_creation_tokens: usage.cache_write,
        reasoning_tokens: reasoning,
        cache_creation_5m_tokens: cache_5m,
        cache_creation_1h_tokens: cache_1h,
        web_search_requests: 0,
        web_fetch_requests: 0,
        reported_total_tokens: None,
        cost_usd: cost,
        message_id: Some(id.to_string()),
        request_id: None,
        source: Some("omp".into()),
        provider: provider.map(String::from),
        project: project.map(String::from),
    })
}

impl CLIParser for OmpParser {
    fn name(&self) -> &str {
        "omp"
    }

    fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    fn file_pattern(&self) -> &str {
        "**/*.jsonl"
    }

    /// `omp gc --apply` archives sessions idle for 30 days by default, but keeps
    /// the newest ones, so an older day can be left with part of its sessions.
    fn log_retention_days(&self) -> Option<i64> {
        Some(30)
    }

    fn collect_files(&self) -> Vec<PathBuf> {
        let mut files = session_files(self.data_dir.clone());
        for (profiles, sessions) in &self.profiles {
            for profile in subdirs(profiles) {
                files.extend(session_files(profile.join(sessions)));
            }
        }
        files
    }

    fn parse_file(&self, path: &Path) -> Result<Vec<UsageEntry>> {
        let file = File::open(path).map_err(ToktrackError::Io)?;
        let mut entries = Vec::new();
        let mut project: Option<String> = None;

        for line in BufReader::new(file).lines() {
            let Ok(line) = line else { continue };
            let mut bytes = line.into_bytes();
            let Ok(line) = simd_json::from_slice::<OmpLine>(&mut bytes) else {
                continue;
            };
            if line.line_type == "session" {
                project = line.cwd.map(String::from).or(project);
            } else if let Some(entry) = usage_entry(line, project.as_deref()) {
                entries.push(entry);
            }
        }

        Ok(entries)
    }

    /// Keep the copy with the highest cost, in the first copy's place: `/tan`
    /// writes zero-cost copies to a path that sorts before the original's.
    fn dedup(&self, entries: Vec<UsageEntry>) -> Vec<UsageEntry> {
        let mut index: HashMap<String, usize> = HashMap::new();
        let mut deduped: Vec<UsageEntry> = Vec::with_capacity(entries.len());
        for entry in entries {
            match entry.dedup_hash().map(|hash| index.entry(hash)) {
                Some(Entry::Occupied(slot)) => {
                    let kept = &mut deduped[*slot.get()];
                    if entry.cost_usd.unwrap_or(0.0) > kept.cost_usd.unwrap_or(0.0) {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const PROJECT: &str = "-tmp-example-project";
    const MAIN: &str = "2026-12-01T09-00-00-000Z_00000000-0000-7000-8000-000000000001";
    const FORK: &str = "2026-12-01T10-00-00-000Z_00000000-0000-7000-8000-000000000002";

    fn fixtures() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/omp/sessions")
    }

    fn parse(file: &str) -> Vec<UsageEntry> {
        OmpParser::with_data_dir(fixtures())
            .parse_file(&fixtures().join(PROJECT).join(file))
            .unwrap()
    }

    fn ids(entries: &[UsageEntry]) -> Vec<&str> {
        entries
            .iter()
            .map(|e| e.message_id.as_deref().unwrap())
            .collect()
    }

    #[test]
    fn test_parses_assistant_message_fields() {
        let entries = parse(&format!("{MAIN}.jsonl"));
        let e = &entries[0];

        assert_eq!(e.message_id.as_deref(), Some("a0000002"));
        assert_eq!(e.model.as_deref(), Some("claude-opus-5-5"));
        assert_eq!(e.provider.as_deref(), Some("anthropic"));
        assert_eq!(e.source.as_deref(), Some("omp"));
        assert_eq!(e.project.as_deref(), Some("/tmp/example-project"));
        assert_eq!(e.timestamp.to_rfc3339(), "2026-12-01T09:00:10+00:00");
        assert_eq!(e.input_tokens, 4);
        assert_eq!(e.cache_read_tokens, 1000);
        assert_eq!(e.cache_creation_tokens, 38199);
        assert_eq!(e.cache_creation_1h_tokens, 38199);
        assert_eq!(e.cost_usd, Some(0.310048));
    }

    #[test]
    fn test_splits_reasoning_out_of_output() {
        let entries = parse(&format!("{MAIN}.jsonl"));
        let e = &entries[0];

        // output 222 of which reasoning 144; totalTokens 39425 on the line
        assert_eq!(e.output_tokens, 78);
        assert_eq!(e.reasoning_tokens, 144);
        assert_eq!(e.total_tokens(), 39425);
    }

    #[test]
    fn test_counts_model_usage_outside_the_conversation() {
        let entries = parse(&format!("{MAIN}.jsonl"));
        let title = entries
            .iter()
            .find(|e| e.message_id.as_deref() == Some("a0000003"))
            .unwrap();

        assert_eq!(title.model.as_deref(), Some("claude-haiku-5-5"));
        assert_eq!(title.provider.as_deref(), Some("anthropic"));
        assert_eq!(title.project.as_deref(), Some("/tmp/example-project"));
        assert_eq!(title.total_tokens(), 520);
        assert_eq!(title.cost_usd, Some(0.0006));
    }

    #[test]
    fn test_skips_lines_without_billed_usage() {
        // Also in the file: a user message, a `task` result with the subagent's
        // usage, a cancelled request with zeros, a message without an id, and a
        // truncated line.
        let entries = parse(&format!("{MAIN}.jsonl"));
        assert_eq!(ids(&entries), ["a0000002", "a0000003", "a0000007"]);
    }

    #[test]
    fn test_history_copied_into_a_fork_counts_once() {
        let fork = parse(&format!("{FORK}.jsonl"));
        assert_eq!(ids(&fork), ["a0000002", "a0000007", "b0000001"]);

        let parser = OmpParser::with_data_dir(fixtures());
        let mut all = parser.parse_all().unwrap();
        all.sort_by_key(|e| e.timestamp);
        assert_eq!(
            ids(&all),
            ["a0000002", "a0000003", "c0000001", "d0000001", "a0000007", "b0000001"]
        );
    }

    fn call(id: &str, cost: f64) -> String {
        format!(
            r#"{{"type":"message","id":"{id}","timestamp":"2026-12-01T09:00:00Z","message":{{"role":"assistant","model":"m","usage":{{"input":10,"output":5,"cost":{{"total":{cost}}}}}}}}}"#
        )
    }

    #[test]
    fn test_tan_copy_does_not_hide_the_cost_of_its_parent() {
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join("project/session.jsonl");
        let tan = temp.path().join("project/session/Tan.jsonl");
        fs::create_dir_all(tan.parent().unwrap()).unwrap();
        fs::write(&parent, [call("a1", 4.0), call("a2", 2.0)].join("\n")).unwrap();
        // The copied calls cost nothing here; the clone's own call does.
        let copied = [call("a1", 0.0), call("a2", 0.0), call("b1", 0.25)];
        fs::write(&tan, copied.join("\n")).unwrap();

        let parser = OmpParser::with_data_dir(temp.path().to_path_buf());
        assert_eq!(parser.collect_files(), [tan, parent]);
        let entries = parser.parse_all().unwrap();
        let costs: Vec<_> = entries.iter().map(|e| e.cost_usd.unwrap()).collect();
        assert_eq!(ids(&entries), ["a1", "a2", "b1"]);
        assert_eq!(costs, [4.0, 2.0, 0.25]);
    }

    #[test]
    fn test_skips_messages_imported_from_other_tools() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("session.jsonl");
        // Without the `foreign_session_import` line, as after a rewind.
        let lines = [
            call(
                "claude-0b8f7f0e-0000-4000-8000-000000000001-assistant-1",
                0.0,
            ),
            call("agy-1a", 0.0),
            call("c1a0de42", 0.5),
        ];
        fs::write(&path, lines.join("\n")).unwrap();

        let entries = OmpParser::with_data_dir(temp.path().to_path_buf())
            .parse_all()
            .unwrap();
        assert_eq!(ids(&entries), ["c1a0de42"]);
    }

    #[test]
    fn test_collects_nested_agents_but_not_staged_or_temporary_files() {
        let temp = tempfile::tempdir().unwrap();
        let session = temp.path().join("project/session");
        for file in [
            "agent.jsonl",
            "agent/nested.jsonl",
            "agent/__advisor.jsonl",
            "agent.log",
            "local/checkout/data.jsonl",
            "node_modules/pkg/data.jsonl",
            ".omp-gc-compress-x1/agent.jsonl",
        ] {
            let path = session.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }

        let files = OmpParser::with_data_dir(temp.path().to_path_buf()).collect_files();
        let expected = ["agent.jsonl", "agent/__advisor.jsonl", "agent/nested.jsonl"];
        let mut found: Vec<PathBuf> = files;
        found.sort();
        let mut expected: Vec<PathBuf> = expected.iter().map(|file| session.join(file)).collect();
        expected.sort();
        assert_eq!(found, expected);
    }

    #[test]
    fn test_collects_every_profile() {
        let temp = tempfile::tempdir().unwrap();
        let config = temp.path().join(".omp");
        let xdg = temp.path().join("data/omp");
        let touch = |path: PathBuf| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "").unwrap();
            path
        };
        let default = touch(config.join("agent/sessions/p/a.jsonl"));
        let work = touch(config.join("profiles/work/agent/sessions/p/b.jsonl"));

        let parser = OmpParser::with_roots(&config, Some(&xdg));
        assert_eq!(parser.data_dir(), config.join("agent/sessions"));
        assert_eq!(parser.collect_files(), [default, work.clone()]);

        // Once the XDG directory exists, omp uses it for the default profile.
        let moved = touch(xdg.join("sessions/p/a.jsonl"));
        let home = touch(xdg.join("profiles/home/sessions/p/c.jsonl"));
        let parser = OmpParser::with_roots(&config, Some(&xdg));
        assert_eq!(parser.data_dir(), xdg.join("sessions"));
        assert_eq!(parser.collect_files(), [moved, work, home]);
    }

    #[test]
    fn test_missing_directory_has_no_files() {
        let parser = OmpParser::with_roots(Path::new("/nonexistent/.omp"), None);
        assert!(parser.collect_files().is_empty());
        assert_eq!(parser.name(), "omp");
    }
}

//! Codex CLI JSONL parser

use crate::types::{PriceModifiers, Result, Speed, ToktrackError, UsageEntry};
use chrono::{DateTime, Utc};
use rayon::prelude::*;
use ruzstd::decoding::{FrameDecoder, StreamingDecoder};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::{read_line, CLIParser, LOG_BUFFER_SIZE};

/// Codex compresses rollouts it has not touched for about a week, in place, to
/// `<name>.jsonl.zst`.
const ZST_ROLLOUT_PATTERN: &str = "**/*.jsonl.zst";

fn is_zst(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "zst")
}

/// Rollout file name with any `.zst` suffix removed, so a compressed rollout
/// and its plain copy share one identity.
fn rollout_name(path: &Path) -> Option<OsString> {
    let path = if is_zst(path) {
        path.with_extension("")
    } else {
        path.to_path_buf()
    };
    path.file_name().map(|name| name.to_os_string())
}

/// Whether a rollout path corresponds to `session_id`. Codex names rollout
/// files `rollout-<timestamp>-<session_id>.jsonl[.zst]`.
fn rollout_matches_session(path: &Path, session_id: &str) -> bool {
    if session_id.is_empty() {
        return false;
    }
    let Some(name) = rollout_name(path) else {
        return false;
    };
    let name = name.to_string_lossy();
    let stem = name.strip_suffix(".jsonl").unwrap_or(&name);
    stem == session_id
        || stem
            .strip_suffix(session_id)
            .is_some_and(|prefix| prefix.ends_with('-'))
}

/// `Read` adapter decoding every zstd frame in sequence. `StreamingDecoder`
/// stops after one frame; the format allows several, and stopping early would
/// silently drop usage. Peeking via `BufRead::fill_buf` keeps the reader type
/// flat instead of chaining a new wrapper box per frame.
struct ZstdFrames<R: BufRead> {
    decoder: Option<StreamingDecoder<R, FrameDecoder>>,
}

impl<R: BufRead> ZstdFrames<R> {
    fn new(source: R) -> io::Result<Self> {
        let decoder = StreamingDecoder::new(source).map_err(zstd_error)?;
        Ok(Self {
            decoder: Some(decoder),
        })
    }
}

impl<R: BufRead> Read for ZstdFrames<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let Some(decoder) = self.decoder.as_mut() else {
                return Ok(0);
            };
            let n = decoder.read(buf).map_err(zstd_error)?;
            if n > 0 || buf.is_empty() {
                return Ok(n);
            }
            // Frame finished: continue with the next frame, if any input remains.
            let Some(mut source) = self.decoder.take().map(|d| d.into_inner()) else {
                return Ok(0);
            };
            if source.fill_buf()?.is_empty() {
                return Ok(0);
            }
            self.decoder = Some(StreamingDecoder::new(source).map_err(zstd_error)?);
        }
    }
}

fn zstd_error(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(format!("zstd: {e}"))
}

/// Open a rollout, transparently decompressing `.jsonl.zst`.
fn open_rollout(path: &Path) -> io::Result<Box<dyn BufRead>> {
    let reader = BufReader::with_capacity(LOG_BUFFER_SIZE, File::open(path)?);
    if is_zst(path) {
        let frames = ZstdFrames::new(reader)?;
        Ok(Box::new(BufReader::with_capacity(LOG_BUFFER_SIZE, frames)))
    } else {
        Ok(Box::new(reader))
    }
}

/// Split `bytes`, which start inside a JSON string, at the end of that string.
/// None when the string holds an escape, so its raw bytes are not its value.
fn split_json_string(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = bytes.iter().position(|b| matches!(b, b'"' | b'\\'))?;
    (bytes[end] == b'"').then(|| (&bytes[..end], &bytes[end + 1..]))
}

/// The line type, and for `event_msg` the payload type, read from the front of
/// a line laid out the way Codex writes it. None for any other layout.
fn leading_types(line: &[u8]) -> Option<(&[u8], Option<&[u8]>)> {
    let (_, mut rest) = split_json_string(line.strip_prefix(br#"{"timestamp":""#)?)?;
    if let Some(ordinal) = rest.strip_prefix(br#","ordinal":"#) {
        let digits = ordinal.iter().take_while(|b| b.is_ascii_digit()).count();
        rest = &ordinal[digits..];
    }
    let (line_type, rest) = split_json_string(rest.strip_prefix(br#","type":""#)?)?;
    if line_type != b"event_msg" {
        return Some((line_type, None));
    }
    let (event, _) = split_json_string(rest.strip_prefix(br#","payload":{"type":""#)?)?;
    Some((line_type, Some(event)))
}

/// Whether `parse_line` could read anything from this line. Nearly all of a
/// rollout is messages and tool output, which the front of the line already
/// rules out. A line laid out differently is always parsed.
fn may_matter(line: &[u8]) -> bool {
    match leading_types(line) {
        Some((b"event_msg", Some(event))) => matches!(
            event,
            b"task_started" | b"thread_settings_applied" | b"token_count"
        ),
        Some((line_type, _)) => matches!(
            line_type,
            b"turn_context" | b"session_meta" | b"token_usage_record"
        ),
        None => true,
    }
}

/// Codex JSONL line types
#[derive(Deserialize)]
struct CodexJsonLine<'a> {
    #[serde(rename = "type")]
    line_type: &'a str,
    timestamp: &'a str,
    #[serde(default)]
    payload: Option<CodexPayload>,
}

#[derive(Deserialize)]
struct CodexPayload {
    #[serde(rename = "type")]
    payload_type: Option<String>,
    #[serde(default)]
    thread_settings: Option<serde_json::Value>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    info: Option<CodexInfo>,
    #[serde(default)]
    id: Option<String>,
    /// Set on a forked session's `session_meta`: the session it was forked from.
    #[serde(default)]
    forked_from_id: Option<String>,
    #[serde(default)]
    model_provider: Option<String>,
    /// Working directory — present on `turn_context` (and sometimes
    /// `session_meta`) payloads; used as the project identifier.
    #[serde(default)]
    cwd: Option<String>,
    /// Usage of one request, on `token_usage_record` lines. Kept untyped so a
    /// different `usage` shape on another line cannot make that line unreadable.
    #[serde(default)]
    usage: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct CodexInfo {
    total_token_usage: Option<CodexTokenUsage>,
    #[serde(default)]
    last_token_usage: Option<CodexTokenUsage>,
}

#[derive(Deserialize, Clone, Default)]
struct CodexTokenUsage {
    input_tokens: u64,
    output_tokens: u64,
    /// Part of `input_tokens`.
    #[serde(default)]
    cached_input_tokens: u64,
    /// Part of `input_tokens`.
    #[serde(default)]
    cache_write_input_tokens: u64,
    /// Not billed separately; only part of the fork-dedup snapshot identity.
    #[serde(default)]
    reasoning_output_tokens: u64,
    /// Not billed separately; only part of the fork-dedup snapshot identity.
    #[serde(default)]
    total_tokens: u64,
}

impl CodexTokenUsage {
    fn is_empty(&self) -> bool {
        self.input_tokens == 0 && self.output_tokens == 0 && self.cached_input_tokens == 0
    }

    /// Usage since `earlier`, a previous cumulative snapshot.
    fn since(&self, earlier: &Self) -> Self {
        Self {
            input_tokens: self.input_tokens.saturating_sub(earlier.input_tokens),
            output_tokens: self.output_tokens.saturating_sub(earlier.output_tokens),
            cached_input_tokens: self
                .cached_input_tokens
                .saturating_sub(earlier.cached_input_tokens),
            cache_write_input_tokens: self
                .cache_write_input_tokens
                .saturating_sub(earlier.cache_write_input_tokens),
            reasoning_output_tokens: self
                .reasoning_output_tokens
                .saturating_sub(earlier.reasoning_output_tokens),
            total_tokens: self.total_tokens.saturating_sub(earlier.total_tokens),
        }
    }
}

/// Raw token data extracted from a token_count event
struct TokenCountData {
    timestamp: DateTime<Utc>,
    total: CodexTokenUsage,
    last: Option<CodexTokenUsage>,
}

/// Directory name of a standard Codex session root. Remote snapshots mirror this
/// name so `collect_files` finds the archive beside it (`crate::services::remote`).
pub const SESSIONS_DIR: &str = "sessions";

/// Sibling directory Codex moves finished sessions into.
pub const ARCHIVED_SESSIONS_DIR: &str = "archived_sessions";

/// Parser for Codex CLI usage data
pub struct CodexParser {
    data_dir: PathBuf,
}

impl CodexParser {
    /// Create a new parser with default data directory.
    ///
    /// Honors `CODEX_HOME` (root; replaces `~/.codex`); sessions live under
    /// `<root>/sessions` and `<root>/archived_sessions`.
    pub fn new() -> Self {
        let root = super::discovery::first_env_dir(&["CODEX_HOME"]).unwrap_or_else(|| {
            directories::BaseDirs::new()
                .map(|d| d.home_dir().join(".codex"))
                .unwrap_or_else(|| {
                    eprintln!("[toktrack] Warning: Could not determine home directory");
                    PathBuf::from(".")
                })
        });
        Self {
            data_dir: root.join(SESSIONS_DIR),
        }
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

        let data: CodexJsonLine = match simd_json::from_slice(line) {
            Ok(d) => d,
            Err(_) => return ParseResult::Skip,
        };

        let payload = match &data.payload {
            Some(p) => p,
            None => return ParseResult::Skip,
        };

        if data.line_type == "turn_context" {
            if payload.model.is_none() && payload.cwd.is_none() {
                return ParseResult::Skip;
            }
            return ParseResult::TurnContext {
                model: payload.model.clone(),
                cwd: payload.cwd.clone(),
            };
        }

        if data.line_type == "session_meta" {
            if payload.id.is_none()
                && payload.forked_from_id.is_none()
                && payload.model_provider.is_none()
                && payload.cwd.is_none()
            {
                return ParseResult::Skip;
            }
            return ParseResult::SessionMeta {
                id: payload.id.clone(),
                forked_from_id: payload.forked_from_id.clone(),
                provider: payload.model_provider.clone(),
                cwd: payload.cwd.clone(),
            };
        }

        if data.line_type == "token_usage_record" {
            return payload
                .usage
                .as_ref()
                .and_then(|usage| CodexTokenUsage::deserialize(usage).ok())
                .map_or(ParseResult::Skip, ParseResult::UsageRecord);
        }

        if data.line_type != "event_msg" {
            return ParseResult::Skip;
        }

        let payload_type = match &payload.payload_type {
            Some(t) => t,
            None => return ParseResult::Skip,
        };

        if payload_type == "task_started" {
            return ParseResult::TurnStarted;
        }

        if payload_type == "thread_settings_applied" {
            // Settings are snapshots. Missing, null, or unknown tiers must clear
            // an earlier tier rather than silently carrying it forward.
            let tier = payload
                .thread_settings
                .as_ref()
                .and_then(|settings| settings.get("service_tier"))
                .and_then(serde_json::Value::as_str);
            return ParseResult::Speed(match tier {
                Some("priority" | "fast") => Speed::Fast,
                Some("flex") => Speed::Flex,
                Some("ultrafast") => Speed::Ultrafast,
                _ => Speed::Standard,
            });
        }

        if payload_type != "token_count" {
            return ParseResult::Skip;
        }

        let info = match &payload.info {
            Some(i) => i,
            None => return ParseResult::Skip,
        };

        let total = match &info.total_token_usage {
            Some(u) => u.clone(),
            None => return ParseResult::Skip,
        };

        let timestamp = match DateTime::parse_from_rfc3339(data.timestamp) {
            Ok(dt) => dt.with_timezone(&Utc),
            Err(_) => {
                eprintln!(
                    "[toktrack] Warning: Invalid timestamp '{}', skipping entry",
                    data.timestamp
                );
                return ParseResult::Skip;
            }
        };

        ParseResult::TokenCount(TokenCountData {
            timestamp,
            total,
            last: info.last_token_usage.clone(),
        })
    }
}

/// Result of parsing a single line
enum ParseResult {
    Skip,
    TurnStarted,
    Speed(Speed),
    TurnContext {
        model: Option<String>,
        cwd: Option<String>,
    },
    SessionMeta {
        id: Option<String>,
        forked_from_id: Option<String>,
        provider: Option<String>,
        cwd: Option<String>,
    },
    UsageRecord(CodexTokenUsage),
    TokenCount(TokenCountData),
}

impl Default for CodexParser {
    fn default() -> Self {
        Self::new()
    }
}

impl CLIParser for CodexParser {
    fn name(&self) -> &str {
        "codex"
    }

    fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    fn file_pattern(&self) -> &str {
        "**/*.jsonl"
    }

    /// Codex has no age-based cleanup, but its rollouts grow large and may be pruned
    /// from outside. A `CACHE_VERSION` bump would then shrink the days whose
    /// rollouts are only partly left.
    fn log_retention_days(&self) -> Option<i64> {
        Some(30)
    }

    // `retroactive_reconciliation` is deliberately left at the default: resumed
    // sessions make old-dated entries in a recent file the norm here, so opting
    // in would force a full reparse on nearly every run. See
    // `test_codex_does_not_reconcile_retroactively`.

    fn collect_files(&self) -> Vec<PathBuf> {
        let collect = |dir: &Path| {
            let mut files =
                super::glob_patterns_under(dir, &[self.file_pattern(), ZST_ROLLOUT_PATTERN]);
            // Both copies can exist briefly while Codex compresses a rollout;
            // read the plain one so the session is not counted twice.
            let plain: HashSet<PathBuf> = files.iter().filter(|p| !is_zst(p)).cloned().collect();
            files.retain(|p| !is_zst(p) || !plain.contains(&p.with_extension("")));
            files
        };
        let mut files = collect(&self.data_dir);
        // Only standard session roots have a sibling archive directory.
        if self.data_dir.file_name() == Some(std::ffi::OsStr::new(SESSIONS_DIR)) {
            if let Some(root) = self.data_dir.parent() {
                // Archiving flattens date directories; rollout filenames remain stable.
                // Compression is ignored: `x.jsonl` and `x.jsonl.zst` are one rollout.
                let active_names: HashSet<OsString> =
                    files.iter().filter_map(|path| rollout_name(path)).collect();
                files.extend(
                    collect(&root.join(ARCHIVED_SESSIONS_DIR))
                        .into_iter()
                        .filter(|path| {
                            !rollout_name(path).is_some_and(|name| active_names.contains(&name))
                        }),
                );
            }
        }
        files
    }

    fn parse_file(&self, path: &Path) -> Result<Vec<UsageEntry>> {
        Ok(self.parse_rollout(path)?.entries)
    }

    /// Parse recently modified rollouts and pull in only the older ancestor
    /// rollouts referenced via `forked_from_id` so fork replays collapse onto
    /// their originals without widening the warm-path window for unrelated
    /// sessions.
    fn parse_recent_files(&self, since: SystemTime) -> Result<Vec<UsageEntry>> {
        let (recent, older): (Vec<PathBuf>, Vec<PathBuf>) =
            self.collect_files().into_iter().partition(|f| {
                f.metadata()
                    .and_then(|m| m.modified())
                    .map(|mtime| mtime >= since)
                    .unwrap_or(true)
            });

        let mut entries = Vec::new();
        let mut parent_of: HashMap<String, String> = HashMap::new();
        let mut parsed_sessions: HashSet<String> = HashSet::new();
        merge_parsed(
            self.parse_rollouts(&recent),
            &mut entries,
            &mut parent_of,
            &mut parsed_sessions,
        );

        let mut searched_parents: HashSet<String> = HashSet::new();
        let mut loaded_older: HashSet<usize> = HashSet::new();
        loop {
            let missing: Vec<String> = parent_of
                .values()
                .filter(|parent| {
                    !parsed_sessions.contains(*parent) && !searched_parents.contains(*parent)
                })
                .cloned()
                .collect();
            if missing.is_empty() {
                break;
            }
            searched_parents.extend(missing.iter().cloned());

            let mut to_load = Vec::new();
            for (idx, path) in older.iter().enumerate() {
                if !loaded_older.contains(&idx)
                    && missing.iter().any(|id| rollout_matches_session(path, id))
                {
                    loaded_older.insert(idx);
                    to_load.push(path.clone());
                }
            }
            if to_load.is_empty() {
                break;
            }
            merge_parsed(
                self.parse_rollouts(&to_load),
                &mut entries,
                &mut parent_of,
                &mut parsed_sessions,
            );
        }

        Ok(finalize_fork_dedup(entries, &parent_of))
    }

    /// Collapse fork replays across files. A fork replays its parent's
    /// token_count events (new timestamps, same cumulative snapshots), and a
    /// fork can itself be forked, so every entry is keyed under the root of its
    /// fork tree: a replay then collides with the original however deep the
    /// chain is, and the earliest copy wins.
    fn parse_and_dedup(&self, files: &[PathBuf]) -> Result<Vec<UsageEntry>> {
        let mut entries = Vec::new();
        let mut parent_of: HashMap<String, String> = HashMap::new();
        let mut parsed_sessions: HashSet<String> = HashSet::new();
        merge_parsed(
            self.parse_rollouts(files),
            &mut entries,
            &mut parent_of,
            &mut parsed_sessions,
        );
        Ok(finalize_fork_dedup(entries, &parent_of))
    }
}

/// Fork links of one rollout: `(session id, forked_from_id)`.
type ForkEdges = Vec<(String, String)>;

struct ParsedRollout {
    entries: Vec<UsageEntry>,
    edges: ForkEdges,
    /// First `session_meta.id` in the file (the rollout's own session, not a
    /// replayed parent's `session_meta`).
    primary_session: Option<String>,
}

fn merge_parsed(
    parsed: Vec<ParsedRollout>,
    entries: &mut Vec<UsageEntry>,
    parent_of: &mut HashMap<String, String>,
    parsed_sessions: &mut HashSet<String>,
) {
    for rollout in parsed {
        if let Some(id) = rollout.primary_session {
            parsed_sessions.insert(id);
        }
        parent_of.extend(rollout.edges);
        entries.extend(rollout.entries);
    }
}

fn finalize_fork_dedup(
    mut entries: Vec<UsageEntry>,
    parent_of: &HashMap<String, String>,
) -> Vec<UsageEntry> {
    for entry in &mut entries {
        if let Some(id) = entry.message_id.take() {
            entry.message_id = Some(fork_root(parent_of, id));
        }
    }
    // First-wins must not depend on file order: the original (earliest)
    // copy wins over its replay, keeping usage on the day it happened.
    entries.sort_by(|a, b| {
        a.timestamp
            .cmp(&b.timestamp)
            .then_with(|| a.message_id.cmp(&b.message_id))
            .then_with(|| a.request_id.cmp(&b.request_id))
    });
    super::dedup_entries(entries)
}

/// Follow `forked_from_id` links to the root session (bounded against cycles).
fn fork_root(parent_of: &HashMap<String, String>, mut id: String) -> String {
    for _ in 0..parent_of.len() {
        match parent_of.get(&id) {
            Some(parent) if *parent != id => id = parent.clone(),
            _ => break,
        }
    }
    id
}

impl CodexParser {
    fn parse_rollouts(&self, files: &[PathBuf]) -> Vec<ParsedRollout> {
        files
            .par_iter()
            .filter_map(|f| match self.parse_rollout(f) {
                Ok(parsed) => Some(parsed),
                Err(e) => {
                    eprintln!("[toktrack] Warning: Failed to parse {:?}: {}", f, e);
                    None
                }
            })
            .collect()
    }

    /// Parse one rollout: its entries (keyed by the session that wrote them),
    /// its fork links (`session id -> forked_from_id`), and its own session id.
    fn parse_rollout(&self, path: &Path) -> Result<ParsedRollout> {
        let mut reader = open_rollout(path).map_err(ToktrackError::Io)?;
        let mut entries: Vec<UsageEntry> = Vec::new();
        let mut current_model: Option<String> = None;
        // A running turn keeps the tier it started with; the tier chosen last
        // applies from the next turn.
        let mut speed = Speed::Standard;
        let mut chosen_speed: Option<Speed> = None;
        let mut in_turn = false;
        let mut primary_session: Option<String> = None;
        let mut session_id: Option<String> = None;
        let mut fork_edges: ForkEdges = Vec::new();
        let mut current_provider: Option<String> = None;
        let mut current_project: Option<String> = None;
        let mut prev_totals = CodexTokenUsage::default();
        // Codex re-emits the same token_count event (byte-identical total AND
        // last usage) within one response, so consecutive identical snapshots
        // must collapse. Both fields key the identity: `last` alone would also
        // drop a turn whose `total` genuinely advanced while `last` repeated.
        let mut prev_key: Option<(u64, u64, u64, u64, u64, u64)> = None;
        // Newer Codex logs each request's usage just before its token_count. The
        // record is authoritative: after a compaction the token_count reports no
        // usage at all, and after a cut-off response it repeats the previous `last`.
        let mut pending_record: Option<CodexTokenUsage> = None;

        let mut line = Vec::new();
        while read_line(&mut reader, &mut line).map_err(ToktrackError::Io)? {
            if !may_matter(&line) {
                continue;
            }

            match self.parse_line(&mut line) {
                ParseResult::Skip => {}
                ParseResult::TurnStarted => {
                    speed = chosen_speed.unwrap_or(speed);
                    in_turn = true;
                }
                ParseResult::Speed(tier) => {
                    // The first settings in a file are those of the running turn.
                    if !in_turn || chosen_speed.is_none() {
                        speed = tier;
                    }
                    chosen_speed = Some(tier);
                }
                ParseResult::TurnContext { model, cwd } => {
                    if model.is_some() {
                        current_model = model;
                    }
                    if cwd.is_some() {
                        current_project = cwd;
                    }
                }
                ParseResult::SessionMeta {
                    id,
                    forked_from_id: meta_forked_from_id,
                    provider,
                    cwd,
                } => {
                    if let (Some(id), Some(parent)) = (&id, meta_forked_from_id) {
                        fork_edges.push((id.clone(), parent));
                    }
                    if let Some(id) = id {
                        if primary_session.is_none() {
                            primary_session = Some(id.clone());
                        }
                        session_id = Some(id);
                    }
                    // Replace unconditionally: if a later session_meta lacks
                    // model_provider_id, the previous provider must NOT stick —
                    // sticking would silently misattribute billing.
                    current_provider = provider;
                    if cwd.is_some() {
                        current_project = cwd;
                    }
                    // Re-emission identity is scoped to one session.
                    prev_key = None;
                    pending_record = None;
                }
                ParseResult::UsageRecord(usage) => pending_record = Some(usage),
                ParseResult::TokenCount(data) => {
                    // Collapse byte-identical re-emissions before anything else.
                    // Identity is (total, last); a repeat of `last` with an
                    // advancing `total` is a distinct turn and must survive.
                    let key = data.last.as_ref().map(|l| {
                        (
                            data.total.input_tokens,
                            data.total.output_tokens,
                            data.total.cached_input_tokens,
                            l.input_tokens,
                            l.output_tokens,
                            l.cached_input_tokens,
                        )
                    });
                    if key.is_some() && prev_key == key {
                        prev_totals = data.total;
                        continue;
                    }
                    // An event without `last` has no identity; letting it
                    // overwrite the key would let the next re-emission through.
                    if key.is_some() {
                        prev_key = key;
                    }

                    // Compute delta: prefer last_token_usage, fallback to diff
                    let delta = data.last.unwrap_or_else(|| data.total.since(&prev_totals));
                    prev_totals = data.total.clone();

                    let usage = pending_record.take().unwrap_or_else(|| delta.clone());
                    if usage.is_empty() {
                        continue;
                    }

                    // Normalize: input_tokens = non-cached only (Claude convention).
                    // Cache writes are part of the input, so they never add to it.
                    let uncached = usage.input_tokens.saturating_sub(usage.cached_input_tokens);
                    let cache_write = usage.cache_write_input_tokens.min(uncached);

                    // Snapshot identity (total + delta). `parse_and_dedup` scopes
                    // it to the fork tree's root session, so a fork's replay of
                    // its parent's events collides with the originals. A replay has
                    // no usage records, so the key uses the event's own delta, unless
                    // that is empty: such a replay is skipped above, and only the
                    // record tells apart compactions of two forks at the same total.
                    let key = if delta.is_empty() { &usage } else { &delta };
                    let dedup_key = format!(
                        "codex:{}:{}:{}:{}:{}:{}:{}:{}:{}",
                        data.total.input_tokens,
                        data.total.cached_input_tokens,
                        data.total.output_tokens,
                        data.total.reasoning_output_tokens,
                        data.total.total_tokens,
                        key.input_tokens,
                        key.cached_input_tokens,
                        key.output_tokens,
                        delta.reasoning_output_tokens
                    );

                    entries.push(UsageEntry {
                        price_modifiers: PriceModifiers {
                            speed,
                            us_only: false,
                        },
                        timestamp: data.timestamp,
                        model: current_model.clone(),
                        input_tokens: uncached - cache_write,
                        output_tokens: usage.output_tokens,
                        cache_read_tokens: usage.cached_input_tokens,
                        cache_creation_tokens: cache_write,
                        reasoning_tokens: 0,
                        cache_creation_5m_tokens: 0,
                        cache_creation_1h_tokens: 0,
                        web_search_requests: 0,
                        web_fetch_requests: 0,
                        reported_total_tokens: None,
                        cost_usd: None,
                        message_id: session_id.clone(),
                        request_id: Some(dedup_key),
                        source: Some("codex".into()),
                        provider: current_provider.clone(),
                        project: current_project.clone(),
                    });
                }
            }
        }

        Ok(ParsedRollout {
            entries,
            edges: fork_edges,
            primary_session,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_may_matter_skips_only_lines_the_parser_ignores() {
        let ts = r#""timestamp":"2026-12-28T05:55:25.487Z""#;
        for skipped in [
            r#","type":"response_item","payload":{"type":"token_count"}}"#,
            r#","ordinal":12,"type":"response_item","payload":{"type":"message"}}"#,
            r#","ordinal":12,"type":"event_msg","payload":{"type":"item_completed"}}"#,
            r#","type":"compacted","payload":{}}"#,
        ] {
            assert!(
                !may_matter(format!("{{{ts}{skipped}").as_bytes()),
                "{skipped}"
            );
        }
        for parsed in [
            r#","type":"session_meta","payload":{"id":"s"}}"#,
            r#","ordinal":0,"type":"turn_context","payload":{"model":"m"}}"#,
            r#","ordinal":3,"type":"token_usage_record","payload":{"usage":{}}}"#,
            r#","type":"event_msg","payload":{"type":"task_started"}}"#,
            r#","type":"event_msg","payload":{"type":"thread_settings_applied"}}"#,
            r#","ordinal":7,"type":"event_msg","payload":{"type":"token_count"}}"#,
            // Layouts Codex does not write today.
            r#","type":"event_msg","payload":{"info":{},"type":"token_count"}}"#,
            r#","payload":{"type":"token_count"},"type":"event_msg"}"#,
            r#", "type": "event_msg", "payload": {"type": "token_count"}}"#,
            r#","type":"event\u005fmsg","payload":{"type":"token_count"}}"#,
        ] {
            assert!(may_matter(format!("{{{ts}{parsed}").as_bytes()), "{parsed}");
        }
        assert!(may_matter(br#"{"type":"event_msg","timestamp":"t"}"#));
    }

    #[test]
    fn test_line_that_is_not_utf8_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rollout-s.jsonl");
        let mut log = concat!(
            r#"{"timestamp":"2026-09-20T00:00:00Z","type":"event_msg","payload":{"type":"token_count","info":"#,
            r#"{"total_token_usage":{"input_tokens":9,"output_tokens":9}},"note":""#
        )
        .as_bytes()
        .to_vec();
        log.extend(b"\xff\"}}\n");
        log.extend(std::fs::read(fixture_path("multi-turn-session.jsonl")).unwrap());
        std::fs::write(&path, log).unwrap();
        let parser = CodexParser::with_data_dir(dir.path().to_path_buf());

        assert_eq!(
            parser.parse_file(&path).unwrap(),
            parser
                .parse_file(&fixture_path("multi-turn-session.jsonl"))
                .unwrap()
        );
    }

    // ---- compressed rollouts (.jsonl.zst) ----

    fn zst(bytes: &[u8]) -> Vec<u8> {
        ruzstd::encoding::compress_to_vec(bytes, ruzstd::encoding::CompressionLevel::Fastest)
    }

    #[test]
    fn test_zst_rollout_parses_like_plain() {
        let plain = fixture_path("multi-turn-session.jsonl");
        let temp = tempfile::tempdir().unwrap();
        let compressed = temp.path().join("rollout.jsonl.zst");
        std::fs::write(&compressed, zst(&std::fs::read(&plain).unwrap())).unwrap();

        let parser = CodexParser::new();
        let expected = parser.parse_file(&plain).unwrap();
        assert!(!expected.is_empty());
        assert_eq!(parser.parse_file(&compressed).unwrap(), expected);
    }

    #[test]
    fn test_multi_frame_zst_reads_every_frame() {
        let plain = fixture_path("multi-turn-session.jsonl");
        let text = std::fs::read_to_string(&plain).unwrap();
        let split = text[..text.len() / 2].rfind('\n').unwrap() + 1;
        let mut bytes = zst(&text.as_bytes()[..split]);
        bytes.extend(zst(&text.as_bytes()[split..]));
        let temp = tempfile::tempdir().unwrap();
        let compressed = temp.path().join("rollout.jsonl.zst");
        std::fs::write(&compressed, bytes).unwrap();

        let parser = CodexParser::new();
        assert_eq!(
            parser.parse_file(&compressed).unwrap(),
            parser.parse_file(&plain).unwrap()
        );
    }

    #[test]
    fn test_corrupt_zst_fails_instead_of_skipping() {
        let bytes = zst(&std::fs::read(fixture_path("multi-turn-session.jsonl")).unwrap());
        let temp = tempfile::tempdir().unwrap();
        let truncated = temp.path().join("rollout.jsonl.zst");
        std::fs::write(&truncated, &bytes[..bytes.len() / 2]).unwrap();

        assert!(CodexParser::new().parse_file(&truncated).is_err());
    }

    #[test]
    fn test_collect_files_reads_zst_and_prefers_plain_copies() {
        let temp = tempfile::tempdir().unwrap();
        let day = temp
            .path()
            .join("sessions")
            .join("2026")
            .join("10")
            .join("01");
        let archived = temp.path().join("archived_sessions");
        std::fs::create_dir_all(&day).unwrap();
        std::fs::create_dir_all(&archived).unwrap();
        for path in [
            day.join("a.jsonl"),
            day.join("a.jsonl.zst"), // mid-compression duplicate of a.jsonl
            day.join("b.jsonl.zst"),
            archived.join("b.jsonl"), // archived copy of the active b
            archived.join("c.jsonl.zst"),
        ] {
            std::fs::write(path, b"").unwrap();
        }

        let mut files = CodexParser::with_data_dir(temp.path().join("sessions")).collect_files();
        files.sort();
        let mut expected = vec![
            day.join("a.jsonl"),
            day.join("b.jsonl.zst"),
            archived.join("c.jsonl.zst"),
        ];
        expected.sort();
        assert_eq!(files, expected);
    }

    // ---- fork replay dedup ----

    /// (input, cached input, output)
    type Usage = (u64, u64, u64);

    fn meta_line(ts: &str, id: &str, forked_from: Option<&str>) -> String {
        let forked = forked_from
            .map(|p| format!(r#","forked_from_id":"{p}""#))
            .unwrap_or_default();
        format!(
            r#"{{"timestamp":"{ts}","type":"session_meta","payload":{{"id":"{id}"{forked},"model_provider":"openai"}}}}"#
        )
    }

    fn context_line(ts: &str) -> String {
        format!(
            r#"{{"timestamp":"{ts}","type":"turn_context","payload":{{"model":"gpt-5.5","cwd":"/work"}}}}"#
        )
    }

    /// token_count with cumulative `total` and per-turn `last` (input, cached, output).
    fn usage_line(ts: &str, total: Usage, last: Usage) -> String {
        let usage = |(i, c, o): Usage| {
            format!(
                r#"{{"input_tokens":{i},"cached_input_tokens":{c},"output_tokens":{o},"reasoning_output_tokens":0,"total_tokens":{}}}"#,
                i + o
            )
        };
        format!(
            r#"{{"timestamp":"{ts}","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{},"last_token_usage":{}}}}}}}"#,
            usage(total),
            usage(last)
        )
    }

    const T1: Usage = (100, 0, 10);
    const T2: Usage = (250, 50, 30);
    const L2: Usage = (150, 50, 20);

    /// Parent session P: two turns on 2026-07-01.
    fn parent_rollout() -> String {
        [
            meta_line("2026-07-01T10:00:00.000Z", "P", None),
            context_line("2026-07-01T10:00:00.001Z"),
            usage_line("2026-07-01T10:00:01.000Z", T1, T1),
            usage_line("2026-07-01T10:05:00.000Z", T2, L2),
        ]
        .join("\n")
    }

    /// A fork of `parent` written on `day`: Codex writes the fork's own
    /// session_meta, replays the parent's session_meta and token_count events
    /// with new timestamps, then appends the fork's own turns.
    fn fork_rollout(
        id: &str,
        parent: &str,
        day: &str,
        replay: &[(Usage, Usage)],
        own: (Usage, Usage),
    ) -> String {
        let mut lines = vec![
            meta_line(&format!("{day}T09:00:00.000Z"), id, Some(parent)),
            meta_line(&format!("{day}T09:00:00.001Z"), parent, None),
            context_line(&format!("{day}T09:00:00.002Z")),
        ];
        for (i, (total, last)) in replay.iter().enumerate() {
            lines.push(usage_line(
                &format!("{day}T09:00:00.{:03}Z", 100 + i),
                *total,
                *last,
            ));
        }
        lines.push(usage_line(&format!("{day}T09:30:00.000Z"), own.0, own.1));
        lines.join("\n")
    }

    fn parse_dir(files: &[(&str, String)]) -> Vec<UsageEntry> {
        let temp = tempfile::tempdir().unwrap();
        let sessions = temp.path().join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        for (name, body) in files {
            std::fs::write(sessions.join(name), body).unwrap();
        }
        CodexParser::with_data_dir(sessions).parse_all().unwrap()
    }

    fn tokens(entries: &[UsageEntry]) -> u64 {
        entries
            .iter()
            .map(|e| e.input_tokens + e.cache_read_tokens + e.output_tokens)
            .sum()
    }

    #[test]
    fn test_fork_replay_collapses_onto_parent_and_keeps_original_day() {
        // The fork file sorts before the parent, so file order alone would
        // keep the replay and drop the original.
        let fork_own = ((400, 60, 55), (150, 10, 25));
        let entries = parse_dir(&[
            (
                "a-fork.jsonl",
                fork_rollout("F", "P", "2026-07-02", &[(T1, T1), (T2, L2)], fork_own),
            ),
            ("b-parent.jsonl", parent_rollout()),
        ]);

        // Per-entry tokens = last.input + last.output: 110 + 170 + 175.
        assert_eq!(entries.len(), 3);
        assert_eq!(tokens(&entries), 455);
        // The parent's originals win, so their usage stays on 2026-07-01.
        let days: Vec<String> = entries
            .iter()
            .map(|e| e.timestamp.date_naive().to_string())
            .collect();
        assert_eq!(days, ["2026-07-01", "2026-07-01", "2026-07-02"]);
        assert!(entries.iter().all(|e| e.message_id.as_deref() == Some("P")));
    }

    #[test]
    fn test_nested_and_sibling_fork_replays_collapse_onto_the_root() {
        // P -> F -> G (a fork of a fork) and P -> S (a sibling of F).
        let f_own = ((400, 60, 55), (150, 10, 25));
        let g_own = ((600, 100, 80), (200, 40, 25));
        let s_own = ((380, 50, 70), (130, 0, 40));
        let entries = parse_dir(&[
            ("p.jsonl", parent_rollout()),
            (
                "f.jsonl",
                fork_rollout("F", "P", "2026-07-02", &[(T1, T1), (T2, L2)], f_own),
            ),
            // G replays P's turns and F's own turn under F's id.
            (
                "g.jsonl",
                fork_rollout("G", "F", "2026-07-03", &[(T1, T1), (T2, L2), f_own], g_own),
            ),
            (
                "s.jsonl",
                fork_rollout("S", "P", "2026-07-04", &[(T1, T1), (T2, L2)], s_own),
            ),
        ]);

        // P's two turns plus one own turn each for F, G and S.
        assert_eq!(entries.len(), 5);
        assert_eq!(tokens(&entries), 110 + 170 + 175 + 225 + 170);
    }

    #[test]
    fn test_unrelated_sessions_with_equal_snapshots_stay_separate() {
        // Same token snapshot in two unrelated sessions: not a replay.
        let entries = parse_dir(&[
            ("p.jsonl", parent_rollout()),
            (
                "q.jsonl",
                [
                    meta_line("2026-07-05T10:00:00.000Z", "Q", None),
                    context_line("2026-07-05T10:00:00.001Z"),
                    usage_line("2026-07-05T10:00:01.000Z", T1, T1),
                ]
                .join("\n"),
            ),
        ]);
        assert_eq!(entries.len(), 3);
    }

    #[test]
    fn test_fork_root_stops_on_cycles() {
        let parent_of = HashMap::from([
            ("a".to_string(), "b".to_string()),
            ("b".to_string(), "a".to_string()),
        ]);
        // Terminates; which member of the cycle is returned does not matter.
        let root = fork_root(&parent_of, "a".to_string());
        assert!(root == "a" || root == "b");
    }

    #[test]
    fn test_identical_deltas_with_advancing_totals_both_survive() {
        // Two distinct turns with identical last_token_usage must stay separate
        // because cumulative total_token_usage advances between them.
        let turn = (100, 20, 15);
        let second_total = (200, 40, 30);
        let rollout = [
            meta_line("2026-07-01T10:00:00.000Z", "P", None),
            context_line("2026-07-01T10:00:00.001Z"),
            usage_line("2026-07-01T10:00:01.000Z", turn, turn),
            usage_line("2026-07-01T10:01:00.000Z", second_total, turn),
        ]
        .join("\n");
        let entries = parse_dir(&[("p.jsonl", rollout)]);
        assert_eq!(entries.len(), 2);
        assert_eq!(tokens(&entries), 230);
    }

    #[test]
    fn test_rollout_matches_session() {
        assert!(rollout_matches_session(
            Path::new("rollout-2026-11-03T12-34-10-01a19f78.jsonl"),
            "01a19f78"
        ));
        assert!(rollout_matches_session(
            Path::new("rollout-2026-11-03T12-34-10-01a19f78.jsonl.zst"),
            "01a19f78"
        ));
        assert!(rollout_matches_session(
            Path::new("01a19f78.jsonl"),
            "01a19f78"
        ));
        assert!(!rollout_matches_session(
            Path::new("rollout-x01a19f78.jsonl"),
            "01a19f78"
        ));
        assert!(!rollout_matches_session(Path::new("01a19f78.jsonl"), ""));
    }

    #[test]
    fn test_parse_recent_files_loads_older_parent_chain_by_forked_from_id_only() {
        use std::time::Duration;
        let temp = tempfile::tempdir().unwrap();
        let sessions = temp.path().join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();

        let now = SystemTime::now();
        let set_age = |path: &Path, days: u64| {
            std::fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(now - Duration::from_secs(days * 86_400))
                .unwrap();
        };

        let f_own = ((400, 60, 55), (150, 10, 25));
        let g_own = ((600, 100, 80), (200, 40, 25));

        let parent_path = sessions.join("rollout-2026-07-01T10-00-00-parent-1.jsonl.zst");
        std::fs::write(
            &parent_path,
            zst(parent_rollout()
                .replace(r#""P""#, r#""parent-1""#)
                .as_bytes()),
        )
        .unwrap();
        set_age(&parent_path, 10);

        let mid_path = sessions.join("rollout-2026-07-05T10-00-00-fork-1.jsonl");
        std::fs::write(
            &mid_path,
            fork_rollout(
                "fork-1",
                "parent-1",
                "2026-07-05",
                &[(T1, T1), (T2, L2)],
                f_own,
            ),
        )
        .unwrap();
        set_age(&mid_path, 5);

        let leaf_path = sessions.join("rollout-2026-07-10T10-00-00-fork-2.jsonl");
        std::fs::write(
            &leaf_path,
            fork_rollout(
                "fork-2",
                "fork-1",
                "2026-07-10",
                &[(T1, T1), (T2, L2), f_own],
                g_own,
            ),
        )
        .unwrap();

        let unrelated_path = sessions.join("rollout-2026-07-02T10-00-00-other-9.jsonl");
        std::fs::write(
            &unrelated_path,
            [
                meta_line("2026-07-02T10:00:00.000Z", "other-9", None),
                context_line("2026-07-02T10:00:00.001Z"),
                usage_line("2026-07-02T10:00:01.000Z", (999, 0, 1), (999, 0, 1)),
            ]
            .join("\n"),
        )
        .unwrap();
        set_age(&unrelated_path, 9);

        let since = now - Duration::from_secs(2 * 86_400);
        let entries = CodexParser::with_data_dir(sessions)
            .parse_recent_files(since)
            .unwrap();

        // Only parent-1 (compressed, 10d old) and fork-1 (5d old) are pulled in
        // alongside fork-2; unrelated other-9 (9d old) is never parsed.
        let days: Vec<String> = entries
            .iter()
            .map(|e| e.timestamp.date_naive().to_string())
            .collect();
        assert_eq!(
            days,
            ["2026-07-01", "2026-07-01", "2026-07-05", "2026-07-10"]
        );
        assert!(entries
            .iter()
            .all(|e| e.message_id.as_deref() == Some("parent-1")));
        assert_eq!(tokens(&entries), 110 + 170 + 175 + 225);
    }

    #[test]
    fn test_codex_fast_tier_transitions() {
        use Speed::{Fast, Flex, Standard, Ultrafast};
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("session.jsonl");
        let mut lines = vec![];
        for (i, tier) in [
            None,
            Some("priority"),
            Some("default"),
            Some("fast"),
            Some("future"),
            Some("priority"),
            None,
            Some("flex"),
            Some("ultrafast"),
            Some("flex"),
            Some("default"),
        ]
        .iter()
        .enumerate()
        {
            if i > 0 {
                lines.push(serde_json::json!({"type":"event_msg", "timestamp":"2026-09-20T00:00:00Z", "payload":{"type":"thread_settings_applied", "thread_settings":{"service_tier":tier}}}).to_string());
            }
            lines.push(serde_json::json!({"type":"event_msg", "timestamp":"2026-09-20T00:00:01Z", "payload":{"type":"token_count", "info":{"total_token_usage":{"input_tokens":(i+1)*100,"output_tokens":(i+1)*10}}}}).to_string());
        }
        std::fs::write(&path, lines.join("\n")).unwrap();
        let entries = CodexParser::with_data_dir(temp.path().into())
            .parse_file(&path)
            .unwrap();
        assert_eq!(
            entries
                .iter()
                .map(|e| e.price_modifiers.speed)
                .collect::<Vec<_>>(),
            vec![
                Standard, Fast, Standard, Fast, Standard, Fast, Standard, Flex, Ultrafast, Flex,
                Standard
            ]
        );
        assert!(entries
            .iter()
            .all(|e| e.input_tokens == 100 && e.output_tokens == 10));
    }

    #[test]
    fn test_codex_tier_chosen_during_a_turn_applies_from_the_next_turn() {
        use serde_json::json;
        use Speed::{Fast, Standard, Ultrafast};
        let event = |payload: serde_json::Value| {
            json!({"type":"event_msg", "timestamp":"2026-09-20T00:00:00Z", "payload":payload})
                .to_string()
        };
        let turn = || event(json!({"type":"task_started"}));
        let tier = |tier: &str| {
            event(
                json!({"type":"thread_settings_applied", "thread_settings":{"service_tier":tier}}),
            )
        };
        let request = |n: u64| {
            let usage = |n: u64| json!({"input_tokens":n * 100, "output_tokens":n * 10});
            event(
                json!({"type":"token_count", "info":{"total_token_usage":usage(n), "last_token_usage":usage(1)}}),
            )
        };
        let speeds = |lines: &[String]| {
            let temp = tempfile::tempdir().unwrap();
            let path = temp.path().join("session.jsonl");
            std::fs::write(&path, lines.join("\n")).unwrap();
            let entries = CodexParser::with_data_dir(temp.path().into())
                .parse_file(&path)
                .unwrap();
            entries
                .iter()
                .map(|e| e.price_modifiers.speed)
                .collect::<Vec<_>>()
        };

        let changed_in_and_between_turns = [
            turn(),
            // A file's first settings are those of the turn already running.
            tier("priority"),
            request(1),
            tier("default"),
            tier("ultrafast"),
            request(2),
            // Compaction writes the settings again.
            tier("ultrafast"),
            request(3),
            event(json!({"type":"task_complete"})),
            turn(),
            // Too late for this turn, even before its first request.
            tier("default"),
            request(4),
            event(json!({"type":"turn_aborted"})),
            tier("priority"),
            turn(),
            // The previous turn's snapshot, written once more.
            request(4),
            tier("default"),
            request(5),
            turn(),
            request(6),
        ];
        assert_eq!(
            speeds(&changed_in_and_between_turns),
            [Fast, Fast, Fast, Ultrafast, Fast, Standard]
        );

        // Codex 0.152 to 0.162 wrote no settings when a session's first turn
        // began, so a compaction can be the first to record that turn's tier.
        let first_recorded_after_a_request = [
            turn(),
            request(1),
            tier("ultrafast"),
            request(2),
            turn(),
            request(3),
        ];
        assert_eq!(
            speeds(&first_recorded_after_a_request),
            [Standard, Ultrafast, Ultrafast]
        );
    }

    #[test]
    fn test_codex_fast_unknown_settings_clear_previous_tier() {
        use serde_json::json;
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("session.jsonl");
        for payload in [
            json!({"type":"thread_settings_applied"}),
            json!({"type":"thread_settings_applied", "thread_settings":null}),
            json!({"type":"thread_settings_applied", "thread_settings":[]}),
            json!({"type":"thread_settings_applied", "thread_settings":true}),
            json!({"type":"thread_settings_applied", "thread_settings":{}}),
            json!({"type":"thread_settings_applied", "thread_settings":{"service_tier":42}}),
            json!({"type":"thread_settings_applied", "thread_settings":{"service_tier":false}}),
        ] {
            let lines = [
                json!({"type":"event_msg", "timestamp":"2026-09-20T00:00:00Z", "payload":{"type":"thread_settings_applied", "thread_settings":{"service_tier":"priority"}}}),
                json!({"type":"event_msg", "timestamp":"2026-09-20T00:00:00Z", "payload":payload}),
                json!({"type":"event_msg", "timestamp":"2026-09-20T00:00:01Z", "payload":{"type":"token_count", "info":{"total_token_usage":{"input_tokens":100,"output_tokens":10}}}}),
            ];
            std::fs::write(
                &path,
                lines
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
            .unwrap();
            let entries = CodexParser::with_data_dir(temp.path().into())
                .parse_file(&path)
                .unwrap();
            assert_eq!(entries.len(), 1, "{payload}");
            assert_eq!(
                entries[0].price_modifiers.speed,
                Speed::Standard,
                "{payload}"
            );
        }
    }

    /// (input, cached input, cache write, output)
    type CacheUsage = (u64, u64, u64, u64);

    fn cache_usage_json((i, c, w, o): CacheUsage) -> serde_json::Value {
        serde_json::json!({"input_tokens":i, "cached_input_tokens":c, "cache_write_input_tokens":w, "output_tokens":o, "reasoning_output_tokens":0, "total_tokens":i + o})
    }

    fn cache_usage_line(total: CacheUsage, last: Option<CacheUsage>) -> String {
        serde_json::json!({"type":"event_msg", "timestamp":"2026-09-20T00:00:01Z", "payload":{"type":"token_count", "info":{"total_token_usage":cache_usage_json(total), "last_token_usage":last.map(cache_usage_json)}}}).to_string()
    }

    /// (input, cache read, cache write, output, total)
    fn token_split(entry: &UsageEntry) -> (u64, u64, u64, u64, u64) {
        (
            entry.input_tokens,
            entry.cache_read_tokens,
            entry.cache_creation_tokens,
            entry.output_tokens,
            entry.total_tokens(),
        )
    }

    #[test]
    fn test_codex_cache_writes_are_split_from_input() {
        let turn = (1_000, 600, 300, 50);
        let entries = parse_dir(&[("s.jsonl", cache_usage_line(turn, Some(turn)))]);

        assert_eq!(entries.len(), 1);
        assert_eq!(token_split(&entries[0]), (100, 600, 300, 50, 1_050));
        // Fork dedup compares this key across files, so cache writes stay out of it.
        assert_eq!(
            entries[0].request_id.as_deref(),
            Some("codex:1000:600:50:0:1050:1000:600:50:0")
        );
    }

    #[test]
    fn test_codex_cache_writes_never_exceed_the_uncached_input() {
        let turn = (1_000, 800, 600, 50);
        let entries = parse_dir(&[("s.jsonl", cache_usage_line(turn, Some(turn)))]);

        assert_eq!(token_split(&entries[0]), (0, 800, 200, 50, 1_050));
    }

    #[test]
    fn test_codex_cache_writes_are_split_from_cumulative_totals() {
        let rollout = [
            cache_usage_line((1_000, 600, 300, 50), None),
            cache_usage_line((2_500, 1_600, 700, 90), None),
        ]
        .join("\n");
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("s.jsonl");
        std::fs::write(&path, rollout).unwrap();

        let entries = CodexParser::with_data_dir(temp.path().into())
            .parse_file(&path)
            .unwrap();

        assert_eq!(
            entries.iter().map(token_split).collect::<Vec<_>>(),
            [(100, 600, 300, 50, 1_050), (100, 1_000, 400, 40, 1_540)]
        );
    }

    fn fixture_path(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("codex")
            .join(name)
    }

    #[test]
    fn test_parse_delta_sum_produces_per_turn_entries() {
        let parser = CodexParser::with_data_dir(PathBuf::from("tests/fixtures/codex"));
        let entries = parser
            .parse_file(&fixture_path("sample-session.jsonl"))
            .unwrap();

        assert_eq!(entries.len(), 2);
    }

    #[test]
    fn test_input_tokens_normalized_for_codex() {
        let parser = CodexParser::with_data_dir(PathBuf::from("tests/fixtures/codex"));
        let entries = parser
            .parse_file(&fixture_path("sample-session.jsonl"))
            .unwrap();

        let e1 = &entries[0];
        assert_eq!(e1.model, Some("o4-mini".to_string()));
        assert_eq!(e1.input_tokens, 125);
        assert_eq!(e1.output_tokens, 75);
        assert_eq!(e1.cache_read_tokens, 25);

        let e2 = &entries[1];
        assert_eq!(e2.model, Some("gpt-4.1".to_string()));
        assert_eq!(e2.input_tokens, 275);
        assert_eq!(e2.output_tokens, 125);
        assert_eq!(e2.cache_read_tokens, 75);
    }

    #[test]
    fn test_delta_sum_matches_expected() {
        let parser = CodexParser::with_data_dir(PathBuf::from("tests/fixtures/codex"));
        let entries = parser
            .parse_file(&fixture_path("multi-turn-session.jsonl"))
            .unwrap();

        assert_eq!(entries.len(), 3);

        assert_eq!(entries[0].input_tokens, 80);
        assert_eq!(entries[0].output_tokens, 50);
        assert_eq!(entries[0].cache_read_tokens, 20);

        assert_eq!(entries[1].input_tokens, 160);
        assert_eq!(entries[1].output_tokens, 70);
        assert_eq!(entries[1].cache_read_tokens, 40);

        assert_eq!(entries[2].input_tokens, 160);
        assert_eq!(entries[2].output_tokens, 80);
        assert_eq!(entries[2].cache_read_tokens, 40);
    }

    #[test]
    fn test_zero_delta_skipped() {
        let parser = CodexParser::with_data_dir(PathBuf::from("tests/fixtures/codex"));
        let entries = parser
            .parse_file(&fixture_path("multi-turn-session.jsonl"))
            .unwrap();

        assert_eq!(entries.len(), 3);
    }

    #[test]
    fn test_byte_identical_reemissions_collapse() {
        // The same token_count event duplicated (identical total AND last):
        // one turn, counted once.
        let parser = CodexParser::with_data_dir(PathBuf::from("tests/fixtures/codex"));
        let entries = parser
            .parse_file(&fixture_path("reemitted-session.jsonl"))
            .unwrap();
        assert_eq!(entries.len(), 3);
        let reemitted_turn: Vec<_> = entries.iter().filter(|e| e.output_tokens == 70).collect();
        assert_eq!(
            reemitted_turn.len(),
            1,
            "re-emitted turn counted more than once"
        );
    }

    #[test]
    fn test_repeated_last_with_advancing_total_survives() {
        // `last` repeating while `total` advances is a distinct turn: the
        // guard must not collapse it (the undercount direction).
        let parser = CodexParser::with_data_dir(PathBuf::from("tests/fixtures/codex"));
        let entries = parser
            .parse_file(&fixture_path("repeated-last-advancing-total.jsonl"))
            .unwrap();
        // Prefer-last path: turn 2's last repeats turn 1's, so its delta is
        // (100 in, 50 out, 20 cached) again -> non-cached input 80, not 0 or
        // a cumulative 100; the point is both turns survive the guard.
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].input_tokens, 80);
        assert_eq!(entries[0].output_tokens, 50);
        assert_eq!(entries[1].input_tokens, 80);
        assert_eq!(entries[1].output_tokens, 50);
    }

    #[test]
    fn test_reemission_after_event_without_last_still_collapses() {
        // A token_count without `last_token_usage` between a turn and its
        // byte-identical re-emission must not clear the dedup memory,
        // otherwise the re-emission is counted as a second turn.
        let parser = CodexParser::with_data_dir(PathBuf::from("tests/fixtures/codex"));
        let entries = parser
            .parse_file(&fixture_path("reemission-around-missing-last.jsonl"))
            .unwrap();

        assert_eq!(entries.len(), 1, "re-emission counted as a second turn");
        assert_eq!(entries[0].input_tokens, 80);
        assert_eq!(entries[0].output_tokens, 50);
        assert_eq!(entries[0].cache_read_tokens, 20);
    }

    #[test]
    fn test_reemission_key_does_not_cross_session_meta() {
        // Dedup identity is scoped to one session: the first turn of a new
        // session_meta must count even if its numbers match the last turn
        // of the previous session.
        let parser = CodexParser::with_data_dir(PathBuf::from("tests/fixtures/codex"));
        let entries = parser
            .parse_file(&fixture_path("reemission-key-across-session-meta.jsonl"))
            .unwrap();

        assert_eq!(entries.len(), 2, "new session's first turn was collapsed");
        for (entry, session) in entries.iter().zip(["session-a", "session-b"]) {
            assert_eq!(entry.message_id, Some(session.to_string()));
            assert_eq!(entry.input_tokens, 80);
            assert_eq!(entry.output_tokens, 50);
            assert_eq!(entry.cache_read_tokens, 20);
        }
    }

    #[test]
    fn test_skip_invalid_lines() {
        let parser = CodexParser::with_data_dir(PathBuf::from("tests/fixtures/codex"));
        let entries = parser
            .parse_file(&fixture_path("sample-session.jsonl"))
            .unwrap();

        assert_eq!(entries.len(), 2);
    }

    #[test]
    fn test_session_id_and_source() {
        let parser = CodexParser::with_data_dir(PathBuf::from("tests/fixtures/codex"));
        let entries = parser
            .parse_file(&fixture_path("sample-session.jsonl"))
            .unwrap();

        for entry in &entries {
            assert_eq!(entry.source, Some("codex".into()));
            assert_eq!(entry.message_id, Some("session-001".to_string()));
        }
    }

    #[test]
    fn test_project_extracted_from_turn_context_cwd() {
        // Real Codex `turn_context.payload` carries `cwd` (and workspace_roots);
        // it must be attached to that session's usage as the project.
        let parser = CodexParser::with_data_dir(PathBuf::from("tests/fixtures/codex"));
        let entries = parser
            .parse_file(&fixture_path("cwd-session.jsonl"))
            .unwrap();

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].project.as_deref(), Some("/work/myrepo"));
        assert_eq!(entries[0].model, Some("gpt-5.5".to_string()));
    }

    #[test]
    fn test_project_none_when_no_cwd() {
        let parser = CodexParser::with_data_dir(PathBuf::from("tests/fixtures/codex"));
        let entries = parser
            .parse_file(&fixture_path("sample-session.jsonl"))
            .unwrap();
        assert!(!entries.is_empty());
        for entry in &entries {
            assert_eq!(entry.project, None);
        }
    }

    #[test]
    fn test_archived_sessions_discovery_and_parsing() {
        let home = tempfile::tempdir().unwrap();
        let sessions = home.path().join("sessions");
        let archived = home.path().join("archived_sessions");
        std::fs::create_dir_all(sessions.join("2026/06/19")).unwrap();
        std::fs::create_dir_all(&archived).unwrap();
        let fixture = std::fs::read_to_string(fixture_path("cwd-session.jsonl")).unwrap();
        let active = sessions.join("2026/06/19/active.jsonl");
        std::fs::write(&active, &fixture).unwrap();
        // Archive moves flatten the date directories. Prefer the active copy.
        std::fs::write(archived.join("active.jsonl"), "invalid archive copy").unwrap();
        let archive_only = archived.join("archived.jsonl");
        std::fs::write(
            &archive_only,
            fixture.replace("sess-cwd-001", "archived-session"),
        )
        .unwrap();
        let parser = CodexParser::with_data_dir(sessions);
        let mut files = parser.collect_files();
        files.sort();
        let mut expected = vec![active, archive_only];
        expected.sort();
        assert_eq!(files, expected);
        assert_eq!(parser.parse_all().unwrap().len(), 2);
        assert_eq!(
            parser
                .parse_recent_files(std::time::UNIX_EPOCH)
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn test_archived_sessions_without_active_directory() {
        let home = tempfile::tempdir().unwrap();
        let archived = home.path().join("archived_sessions");
        std::fs::create_dir_all(&archived).unwrap();
        std::fs::copy(
            fixture_path("cwd-session.jsonl"),
            archived.join("only.jsonl"),
        )
        .unwrap();
        let parser = CodexParser::with_data_dir(home.path().join("sessions"));
        assert_eq!(parser.parse_all().unwrap().len(), 1);
    }

    #[test]
    fn test_archived_sessions_do_not_leak_into_custom_directory() {
        let home = tempfile::tempdir().unwrap();
        let custom = home.path().join("custom");
        let archived = home.path().join("archived_sessions");
        std::fs::create_dir_all(&custom).unwrap();
        std::fs::create_dir_all(&archived).unwrap();
        std::fs::copy(
            fixture_path("cwd-session.jsonl"),
            archived.join("only.jsonl"),
        )
        .unwrap();
        assert!(CodexParser::with_data_dir(custom)
            .collect_files()
            .is_empty());
    }

    #[test]
    fn test_parser_name() {
        let parser = CodexParser::new();
        assert_eq!(parser.name(), "codex");
    }

    #[test]
    fn test_parser_file_pattern() {
        let parser = CodexParser::new();
        assert_eq!(parser.file_pattern(), "**/*.jsonl");
    }

    #[test]
    fn test_codex_home_env_override() {
        let saved = std::env::var("CODEX_HOME").ok();
        std::env::set_var("CODEX_HOME", "/tmp/toktrack-codex-home");
        assert_eq!(
            CodexParser::new().data_dir(),
            Path::new("/tmp/toktrack-codex-home/sessions")
        );
        match saved {
            Some(v) => std::env::set_var("CODEX_HOME", v),
            None => std::env::remove_var("CODEX_HOME"),
        }
    }

    #[test]
    fn test_parse_nonexistent_file() {
        let parser = CodexParser::new();
        let result = parser.parse_file(Path::new("/nonexistent/file.jsonl"));
        assert!(result.is_err());
    }

    #[test]
    fn test_provider_extracted_from_session_meta() {
        // Real Codex CLI v0.116+ writes `session_meta.payload.model_provider`
        // as a lowercase string (e.g. "openai"); verified against live data.
        let parser = CodexParser::with_data_dir(PathBuf::from("tests/fixtures/codex"));
        let entries = parser
            .parse_file(&fixture_path("openai-session.jsonl"))
            .unwrap();

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].provider, Some("openai".to_string()));
        assert_eq!(entries[0].model, Some("o4-mini".to_string()));
        assert_eq!(
            entries[0].message_id,
            Some("019d2e4c-e19a-7662-b2eb-0629d5ddd78b".to_string())
        );
    }

    #[test]
    fn test_provider_resets_when_later_session_meta_omits_it() {
        // A later session_meta without model_provider must clear the previous
        // value; sticking would silently misattribute billing.
        let parser = CodexParser::with_data_dir(PathBuf::from("tests/fixtures/codex"));
        let entries = parser
            .parse_file(&fixture_path("multi-session-meta.jsonl"))
            .unwrap();

        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].provider, Some("openai".to_string()));
        assert_eq!(
            entries[0].message_id,
            Some("session-with-provider".to_string())
        );
        assert_eq!(entries[1].provider, None);
        assert_eq!(
            entries[1].message_id,
            Some("session-without-provider".to_string())
        );
    }

    #[test]
    fn test_provider_none_when_session_meta_lacks_provider() {
        let parser = CodexParser::with_data_dir(PathBuf::from("tests/fixtures/codex"));
        let entries = parser
            .parse_file(&fixture_path("sample-session.jsonl"))
            .unwrap();

        assert!(!entries.is_empty());
        for entry in &entries {
            assert_eq!(entry.provider, None);
        }
    }

    /// Upstream schema canary. Codex has grown `reasoning_output_tokens` and
    /// `cache_write_input_tokens` inside `token_count` since this parser was
    /// written, and serde drops unknown fields silently. `info` also gained
    /// `last_usage_includes_reasoning`, which Codex only uses to estimate
    /// context-window fill, so it does not affect cost. This mirror declares
    /// what we have seen and rejects the rest, over the fixture always and over
    /// the newest real session files when this machine has them.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)] // Fields exist to declare the accepted schema, not to be read
    struct KnownInfo {
        total_token_usage: Option<KnownTokenUsage>,
        last_token_usage: Option<KnownTokenUsage>,
        last_usage_includes_reasoning: Option<bool>,
        model_context_window: Option<serde_json::Value>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)] // Fields exist to declare the accepted schema, not to be read
    struct KnownTokenUsage {
        input_tokens: Option<u64>,
        output_tokens: Option<u64>,
        cached_input_tokens: Option<u64>,
        cache_write_input_tokens: Option<u64>,
        reasoning_output_tokens: Option<u64>,
        total_tokens: Option<u64>,
    }

    /// Newest `count` rollout files on this machine, empty when Codex has never
    /// run here (CI).
    fn recent_local_sessions(count: usize) -> Vec<PathBuf> {
        let Some(dir) = directories::BaseDirs::new().map(|d| d.home_dir().join(".codex")) else {
            return Vec::new();
        };
        let pattern = dir.join("sessions").join("**").join("*.jsonl");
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

    /// Rollout files reach hundreds of MB, so stream and cap instead of reading
    /// the whole file: drift shows up in the first lines just as well.
    const CANARY_LINE_LIMIT: usize = 2_000;

    fn assert_token_count_shape_known(path: &Path) {
        let file = File::open(path).unwrap();
        for (i, line) in BufReader::new(file)
            .lines()
            .take(CANARY_LINE_LIMIT)
            .enumerate()
        {
            let Ok(line) = line else { continue };
            if !line.contains("token_count") {
                continue;
            }
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
                continue;
            };
            let Some(info) = value
                .get("payload")
                .filter(|p| p.get("type").and_then(|t| t.as_str()) == Some("token_count"))
                .and_then(|p| p.get("info"))
                .filter(|info| !info.is_null())
            else {
                continue;
            };
            if let Err(e) = serde_json::from_value::<KnownInfo>(info.clone()) {
                panic!(
                    "Codex token_count schema drifted at {}:{} — {}. Decide whether the new field \
                     affects cost, then add it here (and to CodexInfo/CodexTokenUsage if it does).",
                    path.display(),
                    i + 1,
                    e
                );
            }
        }
    }

    #[test]
    fn test_codex_token_usage_schema_has_no_unknown_fields() {
        assert_token_count_shape_known(&fixture_path("real-shape-token-count.jsonl"));
        for path in recent_local_sessions(5) {
            assert_token_count_shape_known(&path);
        }
    }

    /// Tiers we know how to price. A tier outside this set bills at Standard,
    /// so silent vocabulary growth upstream is an undercount, not an error.
    const KNOWN_SERVICE_TIERS: [&str; 5] = ["default", "priority", "fast", "flex", "ultrafast"];

    /// Tier pricing rests on one field the parser does not own. This asserts
    /// where it lives and what it may say, so a rename, a move out of
    /// `thread_settings`, or a new tier id fails loudly instead of quietly
    /// pricing every tiered request at Standard.
    fn assert_service_tier_shape_known(path: &Path) {
        let file = File::open(path).unwrap();
        for (i, line) in BufReader::new(file)
            .lines()
            .take(CANARY_LINE_LIMIT)
            .enumerate()
        {
            let Ok(line) = line else { continue };
            if !line.contains("thread_settings_applied") {
                continue;
            }
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
                continue;
            };
            let Some(payload) = value.get("payload").filter(|p| {
                p.get("type").and_then(|t| t.as_str()) == Some("thread_settings_applied")
            }) else {
                continue;
            };
            let settings = &payload["thread_settings"];
            assert!(
                settings.is_object() || settings.is_null(),
                "Codex thread_settings is no longer an object at {}:{} — the service_tier lookup \
                 in parse_line reads it as one.",
                path.display(),
                i + 1
            );
            // Older rollouts omit the tier entirely; only a present one is checked.
            let Some(tier) = settings.get("service_tier").filter(|t| !t.is_null()) else {
                continue;
            };
            let known = tier
                .as_str()
                .is_some_and(|t| KNOWN_SERVICE_TIERS.contains(&t));
            assert!(
                known,
                "Codex service_tier drifted to {tier} at {}:{} — decide what rate it bills at, \
                 then add it to KNOWN_SERVICE_TIERS (and to parse_line if it is not Standard).",
                path.display(),
                i + 1
            );
        }
    }

    #[test]
    fn test_codex_service_tier_schema_is_known() {
        assert_service_tier_shape_known(&fixture_path("real-shape-thread-settings.jsonl"));
        for path in recent_local_sessions(5) {
            assert_service_tier_shape_known(&path);
        }
    }

    // ---- token_usage_record ----

    fn usage_json((input, cached, output): Usage) -> String {
        format!(
            r#"{{"input_tokens":{input},"cached_input_tokens":{cached},"output_tokens":{output},"reasoning_output_tokens":0,"total_tokens":{}}}"#,
            input + output
        )
    }

    fn record(usage: Usage) -> String {
        format!(
            r#"{{"timestamp":"2026-10-21T10:00:00Z","type":"token_usage_record","payload":{{"response_id":"r","usage":{}}}}}"#,
            usage_json(usage)
        )
    }

    fn count(total: Usage, last: Usage) -> String {
        usage_line("2026-10-21T10:00:01Z", total, last)
    }

    /// Parse one rollout and return each entry as `(non-cached, cached, output)`.
    fn parse_usage(lines: &[String]) -> Vec<Usage> {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("rollout.jsonl");
        std::fs::write(&path, lines.join("\n")).unwrap();
        CodexParser::new()
            .parse_file(&path)
            .unwrap()
            .iter()
            .map(|e| (e.input_tokens, e.cache_read_tokens, e.output_tokens))
            .collect()
    }

    #[test]
    fn test_compaction_request_is_counted_from_its_usage_record() {
        // The token_count after a compaction reports no usage and an unmoved total.
        let entries = parse_usage(&[
            record((100, 40, 10)),
            count((100, 40, 10), (100, 40, 10)),
            record((500, 200, 30)),
            r#"{"timestamp":"2026-10-21T10:00:00Z","type":"compacted","payload":{"message":""}}"#
                .to_string(),
            count((100, 40, 10), (0, 0, 0)),
        ]);
        assert_eq!(entries, [(60, 40, 10), (300, 200, 30)]);
    }

    #[test]
    fn test_usage_record_overrides_a_stale_last_usage() {
        // A cut-off response advances `total` but repeats the previous `last`.
        let entries = parse_usage(&[
            record((100, 40, 10)),
            count((100, 40, 10), (100, 40, 10)),
            record((300, 100, 128)),
            count((400, 140, 138), (100, 40, 10)),
        ]);
        assert_eq!(entries, [(60, 40, 10), (200, 100, 128)]);
    }

    #[test]
    fn test_usage_record_is_not_spent_on_a_reemitted_token_count() {
        let first = count((100, 40, 10), (100, 40, 10));
        let entries = parse_usage(&[
            record((100, 40, 10)),
            first.clone(),
            record((50, 0, 5)),
            first,
            count((150, 40, 15), (50, 0, 5)),
        ]);
        assert_eq!(entries, [(60, 40, 10), (50, 0, 5)]);
    }

    #[test]
    fn test_fork_replay_without_records_still_deduplicates() {
        // A fork replays token_count events but not the usage records.
        let meta = |id: &str, parent: &str| {
            format!(
                r#"{{"timestamp":"2026-10-21T10:00:00Z","type":"session_meta","payload":{{"id":"{id}"{parent}}}}}"#
            )
        };
        let counts = [
            count((100, 40, 10), (100, 40, 10)),
            count((400, 140, 138), (100, 40, 10)),
            count((400, 140, 138), (0, 0, 0)),
        ];
        let temp = tempfile::tempdir().unwrap();
        let parent = [
            meta("p", ""),
            record((100, 40, 10)),
            counts[0].clone(),
            record((300, 100, 128)),
            counts[1].clone(),
            record((500, 200, 30)),
            counts[2].clone(),
        ];
        let mut fork = vec![meta("f", r#","forked_from_id":"p""#)];
        fork.extend(counts.map(|c| c.replace("2026-10-21", "2026-10-22")));
        std::fs::write(temp.path().join("p.jsonl"), parent.join("\n")).unwrap();
        std::fs::write(temp.path().join("f.jsonl"), fork.join("\n")).unwrap();

        let entries = CodexParser::with_data_dir(temp.path().to_path_buf())
            .parse_all()
            .unwrap();
        let total: u64 = entries.iter().map(UsageEntry::total_tokens).sum();
        assert_eq!((entries.len(), total), (3, 110 + 428 + 530));
    }

    #[test]
    fn test_compactions_in_sibling_forks_are_both_counted() {
        // Both forks compact right after the replay, so their token_counts are
        // identical and only the usage records differ.
        let temp = tempfile::tempdir().unwrap();
        for (id, compaction) in [("a", (500, 0, 30)), ("b", (600, 0, 40))] {
            let rollout = [
                meta_line("2026-10-22T10:00:00Z", id, Some("p")),
                count((100, 40, 10), (100, 40, 10)),
                record(compaction),
                count((100, 40, 10), (0, 0, 0)),
            ];
            std::fs::write(temp.path().join(format!("{id}.jsonl")), rollout.join("\n")).unwrap();
        }
        let entries = CodexParser::with_data_dir(temp.path().to_path_buf())
            .parse_all()
            .unwrap();
        let total: u64 = entries.iter().map(UsageEntry::total_tokens).sum();
        assert_eq!((entries.len(), total), (3, 110 + 530 + 640));
    }
}

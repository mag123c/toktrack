//! Antigravity IDE / CLI parser.
//!
//! Antigravity (Google's agentic IDE, built on Codeium/Windsurf tech) persists
//! agent token usage locally in **per-conversation SQLite databases**, as
//! **protobuf blobs** — not JSON. One DB per trajectory:
//! - IDE / CLI / ACP: `~/.gemini/antigravity*/conversations/<trajectory_id>.db`
//!   (covers `antigravity`, `antigravity-ide`, `antigravity-cli`, `antigravity-acp`,
//!   and future app-data directory names). Additional `.gemini`-style roots
//!   (e.g. ACP hosts launching `agy --gemini-dir <dir>`) can be appended via the
//!   `ANTIGRAVITY_GEMINI_DIRS` OS path-list environment variable.
//!
//! Token usage lives in the `gen_metadata` table (one row per model
//! generation). Each `data` blob is a wrapper message:
//! - field 1  `metadata` → `ChatModelMetadata`
//! - field 4  `generation_id` (uuid string; not used)
//!
//! The `ChatModelMetadata` (field 1) carries:
//! - field 4  `usage` → `ModelUsageStats`
//!     - 1 `model`                   (enum; the only model id on `steps` rows)
//!     - 2 `input_tokens`            (non-cached input)
//!     - 3 `output_tokens`          (= thinking + response; not used directly)
//!     - 4 `cache_write_tokens`
//!     - 5 `cache_read_tokens`
//!     - 9 `thinking_output_tokens` (reasoning)
//!     - 10 `response_output_tokens` (visible output)
//!     - 11 `response_id`           (string; unique per generation)
//! - field 9  `chat_start_metadata` → field 4 `Timestamp {1 seconds, 2 nanos}`
//!   (no longer written by agy 1.5.12+, see below)
//! - field 19 `response_model`      (string model id, e.g. `gemini-3-flash-a`)
//! - field 20 `custom_metadata`     (`map<string,string>`; `last_step_index`)
//!
//! When `created_at` is absent, the generation is dated from the `steps` table:
//! its response is step `last_step_index + 1`, whose `metadata`
//! (`CortexStepMetadata`) field 1 is `created_at`. Step `last_step_index` is the
//! fallback, then the DB mtime. Live DBs run in WAL mode, so "modified" means
//! the later of `<db>` and `<db>-wal`.
//!
//! Context checkpoints are model calls too, but are recorded only in `steps`:
//! rows with `step_type` 23 whose `metadata` field 9 is a `ModelUsageStats`.
//! Other steps repeat the usage of their generation and are not read.
//!
//! The session's working directory (used as the project key) is stored once per
//! DB in `trajectory_metadata_blob` (field 7, or field 1→1) as a `file://` URI.
//!
//! The field numbers were reverse-engineered (2026-06-24) from the Antigravity
//! IDE language-server binary's embedded proto descriptors
//! (`resources/app/extensions/antigravity/bin/language_server_*`) and validated
//! against real sessions (`output_tokens == thinking + response`). The binary
//! exposes no semantic Antigravity version, so this layout is pinned to that
//! extraction; field numbers may drift across versions, so decoding is defensive:
//! any malformed/under-specified blob is skipped rather than panicking.

use crate::types::{Result, UsageEntry};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, OpenFlags};

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::CLIParser;

/// Minimal protobuf wire-format reader. Only what we need: iterate top-level
/// fields and pluck the first varint / length-delimited value by field number.
/// No schema, no allocation — slices borrow the input buffer.
mod proto {
    /// A single decoded wire value. Fixed-width variants are retained only so
    /// iteration stays in sync; the getters ignore them.
    enum Wire<'a> {
        Varint(u64),
        Bytes(&'a [u8]),
        /// 32/64-bit fixed fields. We never read the value — the variant exists
        /// only so iteration stays byte-aligned past such fields.
        Fixed,
    }

    fn read_varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
        let mut result = 0u64;
        let mut shift = 0u32;
        loop {
            let byte = *buf.get(*pos)?;
            *pos += 1;
            result |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(result);
            }
            shift += 7;
            if shift >= 64 {
                return None;
            }
        }
    }

    struct Reader<'a> {
        buf: &'a [u8],
        pos: usize,
    }

    impl<'a> Iterator for Reader<'a> {
        type Item = (u64, Wire<'a>);

        fn next(&mut self) -> Option<Self::Item> {
            if self.pos >= self.buf.len() {
                return None;
            }
            let tag = read_varint(self.buf, &mut self.pos)?;
            let field = tag >> 3;
            let value = match tag & 7 {
                0 => Wire::Varint(read_varint(self.buf, &mut self.pos)?),
                1 => {
                    let end = self.pos.checked_add(8)?;
                    if end > self.buf.len() {
                        return None;
                    }
                    self.pos = end;
                    Wire::Fixed
                }
                2 => {
                    let len = read_varint(self.buf, &mut self.pos)? as usize;
                    let end = self.pos.checked_add(len)?;
                    let slice = self.buf.get(self.pos..end)?;
                    self.pos = end;
                    Wire::Bytes(slice)
                }
                5 => {
                    let end = self.pos.checked_add(4)?;
                    if end > self.buf.len() {
                        return None;
                    }
                    self.pos = end;
                    Wire::Fixed
                }
                _ => return None, // unknown wire type (groups 3/4 or reserved 6/7): no schema to skip it, so stop
            };
            Some((field, value))
        }
    }

    fn fields(buf: &[u8]) -> Reader<'_> {
        Reader { buf, pos: 0 }
    }

    /// First varint value for `field` (0 if absent — callers treat missing
    /// token counts as zero). First-match is safe here: each field appears at
    /// most once per blob, so protobuf's last-wins rule for singular scalars
    /// never matters.
    pub fn varint(buf: &[u8], field: u64) -> Option<u64> {
        fields(buf).find_map(|(f, v)| match v {
            Wire::Varint(n) if f == field => Some(n),
            _ => None,
        })
    }

    /// First length-delimited value (sub-message or string bytes) for `field`.
    /// Like `varint`, first-match is safe: each field occurs at most once per blob.
    pub fn bytes(buf: &[u8], field: u64) -> Option<&[u8]> {
        fields(buf).find_map(|(f, v)| match v {
            Wire::Bytes(b) if f == field => Some(b),
            _ => None,
        })
    }

    /// First length-delimited value for `field` decoded as UTF-8.
    pub fn string(buf: &[u8], field: u64) -> Option<&str> {
        bytes(buf, field).and_then(|b| std::str::from_utf8(b).ok())
    }

    /// Every length-delimited value for a repeated `field` (e.g. map entries).
    pub fn all_bytes(buf: &[u8], field: u64) -> impl Iterator<Item = &[u8]> {
        fields(buf).filter_map(move |(f, v)| match v {
            Wire::Bytes(b) if f == field => Some(b),
            _ => None,
        })
    }
}

const CONVERSATION_PATTERN: &str = "antigravity*/conversations/*.db";
const EXTRA_DIRS_ENV: &str = "ANTIGRAVITY_GEMINI_DIRS";

/// `CORTEX_STEP_TYPE_CHECKPOINT`.
const CHECKPOINT_STEP_TYPE: i64 = 23;

/// Parser for Antigravity IDE/CLI/ACP usage data.
pub struct AntigravityParser {
    /// Primary `~/.gemini` root (honors `GEMINI_CLI_HOME`). Conversation DBs
    /// live under `antigravity*/conversations/`.
    data_dir: PathBuf,
    /// Additional `.gemini`-style roots (from `ANTIGRAVITY_GEMINI_DIRS`),
    /// scanned alongside `data_dir` with [`CONVERSATION_PATTERN`].
    extra_dirs: Vec<PathBuf>,
    source: &'static str,
}

impl AntigravityParser {
    /// Create a parser with the default data directory (`~/.gemini`, or
    /// `$GEMINI_CLI_HOME/.gemini`) plus any roots in `ANTIGRAVITY_GEMINI_DIRS`.
    pub fn new() -> Self {
        let base = super::discovery::first_env_dir(&["GEMINI_CLI_HOME"])
            .or_else(|| directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf()))
            .unwrap_or_else(|| {
                eprintln!("[toktrack] Warning: Could not determine home directory");
                PathBuf::from(".")
            });
        let extra_dirs = super::discovery::env_dir_list(EXTRA_DIRS_ENV);
        Self::with_data_dirs(base.join(".gemini"), extra_dirs)
    }

    /// Create a parser rooted at a single custom `.gemini`-style directory (the
    /// dir that directly contains `antigravity*/conversations/`).
    #[allow(dead_code)] // Part of library API; used in tests
    pub fn with_data_dir(data_dir: PathBuf) -> Self {
        Self::with_data_dirs(data_dir, Vec::new())
    }

    /// Create a parser rooted at `data_dir` plus additive `.gemini`-style
    /// `extra_dirs`, each scanned with `antigravity*/conversations/*.db`.
    pub fn with_data_dirs(data_dir: PathBuf, extra_dirs: Vec<PathBuf>) -> Self {
        Self {
            data_dir,
            extra_dirs,
            source: "antigravity",
        }
    }

    /// Read every `gen_metadata` blob from one conversation DB and decode it into
    /// a `UsageEntry`. Open failures and undecodable rows yield nothing (warned,
    /// never fatal) so one corrupt DB can't sink the whole scan.
    fn parse_db(&self, path: &Path) -> Vec<UsageEntry> {
        let conn = match Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY) {
            Ok(c) => c,
            Err(e) => {
                eprintln!(
                    "[toktrack] Warning: failed to open Antigravity db {:?}: {}",
                    path, e
                );
                return Vec::new();
            }
        };

        let project = read_project(&conn);
        let trajectory_id = read_trajectory_id(&conn);
        let fallback_ts = file_mtime(path);
        let mut steps = StepTimes::new(&conn);

        let generations = read_gen_metadata(&conn);
        let mut entries: Vec<UsageEntry> = generations
            .iter()
            .filter_map(|data| {
                decode_entry(
                    data,
                    project.as_deref(),
                    trajectory_id.as_deref(),
                    |idx| steps.created_at(idx),
                    fallback_ts,
                    self.source,
                )
            })
            .collect();

        // Appended after the generations, so `parse_and_dedup` drops a checkpoint
        // that `gen_metadata` also records under the same response id.
        entries.extend(read_checkpoints(&conn).iter().filter_map(|meta| {
            let usage = proto::bytes(meta, 9)?;
            let timestamp = proto::bytes(meta, 1)
                .and_then(decode_proto_timestamp)
                .unwrap_or(fallback_ts);
            usage_entry(
                usage,
                proto::varint(usage, 1).and_then(|m| model_for_enum(&generations, m)),
                || timestamp,
                project.as_deref(),
                trajectory_id.as_deref(),
                self.source,
            )
        }));
        entries
    }
}

/// `steps.metadata` (`CortexStepMetadata`) `created_at` lookups by step index.
/// A missing `steps` table, row, or field yields `None`.
struct StepTimes<'c> {
    stmt: Option<rusqlite::Statement<'c>>,
}

impl<'c> StepTimes<'c> {
    fn new(conn: &'c Connection) -> Self {
        Self {
            stmt: conn
                .prepare("SELECT metadata FROM steps WHERE idx = ?1")
                .ok(),
        }
    }

    /// `CortexStepMetadata.created_at(1) = Timestamp {1 seconds, 2 nanos}`.
    fn created_at(&mut self, idx: u64) -> Option<DateTime<Utc>> {
        let idx = i64::try_from(idx).ok()?;
        let meta: Vec<u8> = self.stmt.as_mut()?.query_row([idx], |r| r.get(0)).ok()?;
        decode_proto_timestamp(proto::bytes(&meta, 1)?)
    }
}

/// Decode one `gen_metadata` blob (`ChatModelMetadata`) into a `UsageEntry`.
/// Returns `None` for blobs missing the usage sub-message or carrying no tokens.
fn decode_entry(
    data: &[u8],
    project: Option<&str>,
    trajectory_id: Option<&str>,
    mut step_created_at: impl FnMut(u64) -> Option<DateTime<Utc>>,
    fallback_ts: DateTime<Utc>,
    source: &'static str,
) -> Option<UsageEntry> {
    let cmm = proto::bytes(data, 1)?; // ChatModelMetadata
    let usage = proto::bytes(cmm, 4)?; // ModelUsageStats

    // agy 1.5.12+ no longer writes `chat_start_metadata.created_at`. The
    // generation's response is step `last_step_index + 1` (its input ends at
    // `last_step_index`), so date it from that step's `created_at`. Failed or
    // in-flight generations have no response step yet; their input step is at
    // most a few seconds earlier (once a later parse sees the response step the
    // date may shift, which only matters across midnight).
    let timestamp = || {
        decode_timestamp(cmm)
            .or_else(|| {
                let last = last_step_index(cmm)?;
                last.checked_add(1)
                    .and_then(&mut step_created_at)
                    .or_else(|| step_created_at(last))
            })
            .unwrap_or(fallback_ts)
    };
    usage_entry(
        usage,
        response_model(cmm),
        timestamp,
        project,
        trajectory_id,
        source,
    )
}

/// `ChatModelMetadata.response_model` (f19), if set.
fn response_model(cmm: &[u8]) -> Option<&str> {
    proto::string(cmm, 19).filter(|s| !s.is_empty())
}

/// Name of the model behind a `ModelUsageStats.model` enum value, taken from a
/// generation in the same conversation that used it.
fn model_for_enum(generations: &[Vec<u8>], model: u64) -> Option<&str> {
    generations.iter().find_map(|data| {
        let cmm = proto::bytes(data, 1)?;
        let used = proto::varint(proto::bytes(cmm, 4)?, 1)?;
        (used == model).then(|| response_model(cmm)).flatten()
    })
}

/// Build the entry for one `ModelUsageStats`, or `None` if it carries no tokens.
/// `timestamp` is only evaluated for calls that do.
fn usage_entry(
    usage: &[u8],
    raw_model: Option<&str>,
    timestamp: impl FnOnce() -> DateTime<Utc>,
    project: Option<&str>,
    trajectory_id: Option<&str>,
    source: &'static str,
) -> Option<UsageEntry> {
    let input_tokens = proto::varint(usage, 2).unwrap_or(0);
    let cache_creation_tokens = proto::varint(usage, 4).unwrap_or(0);
    let cache_read_tokens = proto::varint(usage, 5).unwrap_or(0);
    let reasoning_tokens = proto::varint(usage, 9).unwrap_or(0);
    let output_tokens = proto::varint(usage, 10).unwrap_or(0);

    // Skip rows with no usage (e.g. interrupted/empty generations). Sum with
    // `saturating_add`: the counts are raw varints from an untrusted blob, so a
    // corrupt DB could carry oversized values that would overflow a plain `+`
    // (panic in debug, wrap in release) — the module contract is skip, never panic.
    let total = [
        input_tokens,
        output_tokens,
        cache_read_tokens,
        cache_creation_tokens,
        reasoning_tokens,
    ]
    .into_iter()
    .fold(0u64, u64::saturating_add);
    if total == 0 {
        return None;
    }

    let message_id = proto::string(usage, 11).map(String::from);
    let timestamp = timestamp();

    // `gemini-default` (and a missing model) is Antigravity's placeholder for
    // whatever the default Gemini was at the time — not a fixed model id.
    let model = match raw_model {
        Some(m)
            if matches!(
                m.to_lowercase().as_str(),
                "gemini-default" | "gemini/default"
            ) =>
        {
            Some(resolve_gemini_default(timestamp.timestamp()).to_string())
        }
        Some(m) => Some(m.to_string()),
        None => Some(resolve_gemini_default(timestamp.timestamp()).to_string()),
    };

    Some(UsageEntry {
        price_modifiers: Default::default(),
        timestamp,
        model,
        // `input_tokens` is already the non-cached input (cache reads are a
        // separate field), matching the v2 contract — no subtraction needed.
        input_tokens,
        // `response_output_tokens` is the visible output; `thinking_output_tokens`
        // is reasoning. Their sum equals ModelUsageStats `output_tokens` (f3), so
        // splitting here keeps the contract (output excludes reasoning) without
        // double-counting.
        output_tokens,
        cache_read_tokens,
        cache_creation_tokens,
        reasoning_tokens,
        cache_creation_5m_tokens: 0,
        cache_creation_1h_tokens: 0,
        web_search_requests: 0,
        web_fetch_requests: 0,
        reported_total_tokens: None,
        cost_usd: None,
        message_id,
        request_id: trajectory_id.map(String::from),
        source: Some(source.into()),
        provider: None,
        project: project.map(String::from),
    })
}

/// Map a `gemini-default`/missing-model record to the concrete Gemini model
/// that Antigravity served at `ts` (unix seconds). Boundaries are exclusive
/// upper bounds — a record exactly at a boundary belongs to the later bucket:
/// `< 2025-03-25` → 2.0-flash, `< 2026-05-19` → 2.5-flash, else 3.5-flash.
fn resolve_gemini_default(ts: i64) -> &'static str {
    if ts < 1742860800 {
        "gemini-2.0-flash"
    } else if ts < 1779148800 {
        "gemini-2.5-flash"
    } else {
        "gemini-3.5-flash"
    }
}

/// `ChatModelMetadata.chat_start_metadata(9).timestamp(4) = {seconds(1), nanos(2)}`.
fn decode_timestamp(cmm: &[u8]) -> Option<DateTime<Utc>> {
    let start = proto::bytes(cmm, 9)?;
    decode_proto_timestamp(proto::bytes(start, 4)?)
}

/// `google.protobuf.Timestamp {1 seconds, 2 nanos}`.
fn decode_proto_timestamp(ts: &[u8]) -> Option<DateTime<Utc>> {
    let seconds = i64::try_from(proto::varint(ts, 1)?).ok()?;
    let nanos = u32::try_from(proto::varint(ts, 2).unwrap_or(0)).unwrap_or(0);
    DateTime::from_timestamp(seconds, nanos)
}

/// `last_step_index` from `ChatModelMetadata.custom_metadata` (f20,
/// `map<string, string>`: entry key f1, value f2).
fn last_step_index(cmm: &[u8]) -> Option<u64> {
    proto::all_bytes(cmm, 20)
        .find(|entry| proto::string(entry, 1) == Some("last_step_index"))
        .and_then(|entry| proto::string(entry, 2)?.parse().ok())
}

/// Workspace folder URI from `trajectory_metadata_blob` (field 7, or field 1→1),
/// normalized to a plain path for use as the project key.
fn read_project(conn: &Connection) -> Option<String> {
    let blob: Vec<u8> = conn
        .query_row(
            "SELECT data FROM trajectory_metadata_blob LIMIT 1",
            [],
            |r| r.get(0),
        )
        .ok()?;
    let uri = proto::string(&blob, 7)
        .or_else(|| proto::bytes(&blob, 1).and_then(|m| proto::string(m, 1)))?;
    Some(workspace_path(uri))
}

/// Trajectory id (used as `request_id` for dedup), if the table is present.
fn read_trajectory_id(conn: &Connection) -> Option<String> {
    conn.query_row(
        "SELECT trajectory_id FROM trajectory_meta LIMIT 1",
        [],
        |r| r.get(0),
    )
    .ok()
}

/// `steps.metadata` of every context checkpoint. Missing table or unreadable
/// rows → skipped, as for the optional step timestamps.
fn read_checkpoints(conn: &Connection) -> Vec<Vec<u8>> {
    let Ok(mut stmt) = conn.prepare("SELECT metadata FROM steps WHERE step_type = ?1 ORDER BY idx")
    else {
        return Vec::new();
    };
    stmt.query_map([CHECKPOINT_STEP_TYPE], |r| r.get(0))
        .map(|rows| rows.filter_map(std::result::Result::ok).collect())
        .unwrap_or_default()
}

/// All `gen_metadata` blobs in insertion order. Missing table → empty.
fn read_gen_metadata(conn: &Connection) -> Vec<Vec<u8>> {
    let mut stmt = match conn.prepare("SELECT data FROM gen_metadata ORDER BY idx") {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let rows = match stmt.query_map([], |r| r.get::<_, Vec<u8>>(0)) {
        Ok(rows) => rows,
        Err(_) => return Vec::new(),
    };
    // Warn on the first few unreadable rows, then summarize the rest, so a
    // partially-written DB can't flood stderr with one warning per corrupt row.
    // Skipped rows are never fatal — the contract is "warned, never fatal".
    const MAX_ROW_WARNINGS: usize = 5;
    let mut blobs = Vec::new();
    let mut failed = 0usize;
    for row in rows {
        match row {
            Ok(data) => blobs.push(data),
            Err(e) => {
                if failed < MAX_ROW_WARNINGS {
                    eprintln!(
                        "[toktrack] Warning: failed to read Antigravity gen_metadata row: {}",
                        e
                    );
                }
                failed += 1;
            }
        }
    }
    if failed > MAX_ROW_WARNINGS {
        eprintln!(
            "[toktrack] Warning: skipped {} more unreadable Antigravity gen_metadata row(s)",
            failed - MAX_ROW_WARNINGS
        );
    }
    blobs
}

/// Strip the `file://` scheme and a leading slash before a Windows drive letter,
/// e.g. `file:///g:/Scripts/x` → `g:/Scripts/x`; `file:///home/x` → `/home/x`.
fn workspace_path(uri: &str) -> String {
    let p = uri.strip_prefix("file://").unwrap_or(uri);
    let bytes = p.as_bytes();
    if bytes.len() >= 3 && bytes[0] == b'/' && bytes[2] == b':' {
        p[1..].to_string()
    } else {
        p.to_string()
    }
}

/// Last write to a conversation DB: the later of `<db>` and `<db>-wal`. Live
/// conversations append to the WAL, so the main file's mtime only moves on a
/// checkpoint. `None` if neither mtime is readable.
fn db_mtime(path: &Path) -> Option<SystemTime> {
    let mtime = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    mtime(path).max(mtime(Path::new(&wal)))
}

/// DB mtime (see [`db_mtime`]) as a UTC datetime; falls back to `now` if
/// unavailable. Used only when a row carries no timestamp at all.
fn file_mtime(path: &Path) -> DateTime<Utc> {
    db_mtime(path)
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .and_then(|secs| DateTime::from_timestamp(secs, 0))
        .unwrap_or_else(Utc::now)
}

impl Default for AntigravityParser {
    fn default() -> Self {
        Self::new()
    }
}

impl CLIParser for AntigravityParser {
    fn name(&self) -> &str {
        self.source
    }

    fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Glob pattern applied beneath `data_dir` and each entry in `extra_dirs`.
    fn file_pattern(&self) -> &str {
        CONVERSATION_PATTERN
    }

    fn collect_files(&self) -> Vec<PathBuf> {
        let mut seen_roots: HashSet<&Path> = HashSet::new();
        let mut seen_files: HashSet<PathBuf> = HashSet::new();
        let mut out = Vec::new();
        for root in std::iter::once(self.data_dir.as_path())
            .chain(self.extra_dirs.iter().map(PathBuf::as_path))
        {
            if !seen_roots.insert(root) {
                continue;
            }
            for path in super::glob_patterns_under(root, &[CONVERSATION_PATTERN]) {
                if seen_files.insert(path.clone()) {
                    out.push(path);
                }
            }
        }
        out
    }

    fn parse_file(&self, path: &Path) -> Result<Vec<UsageEntry>> {
        Ok(self.parse_db(path))
    }

    /// Like the default, but a DB counts as recent when its `-wal` changed too
    /// (see [`db_mtime`]); otherwise new rows in a live conversation are skipped.
    fn parse_recent_files(&self, since: SystemTime) -> Result<Vec<UsageEntry>> {
        let recent: Vec<PathBuf> = self
            .collect_files()
            .into_iter()
            .filter(|f| db_mtime(f).is_none_or(|t| t >= since))
            .collect();
        self.parse_and_dedup(&recent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;
    use tempfile::TempDir;

    fn enc_varint(out: &mut Vec<u8>, mut n: u64) {
        loop {
            let mut byte = (n & 0x7f) as u8;
            n >>= 7;
            if n != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if n == 0 {
                break;
            }
        }
    }

    fn field_varint(out: &mut Vec<u8>, field: u64, n: u64) {
        enc_varint(out, field << 3);
        enc_varint(out, n);
    }

    fn field_bytes(out: &mut Vec<u8>, field: u64, b: &[u8]) {
        enc_varint(out, (field << 3) | 2);
        enc_varint(out, b.len() as u64);
        out.extend_from_slice(b);
    }

    #[allow(clippy::too_many_arguments)]
    fn model_usage_stats(
        input: u64,
        response_out: u64,
        thinking: u64,
        cache_read: u64,
        cache_write: u64,
        response_id: &str,
    ) -> Vec<u8> {
        let mut u = Vec::new();
        field_varint(&mut u, 2, input);
        field_varint(&mut u, 3, thinking + response_out); // output_tokens (= think+resp)
        if cache_write > 0 {
            field_varint(&mut u, 4, cache_write);
        }
        if cache_read > 0 {
            field_varint(&mut u, 5, cache_read);
        }
        field_varint(&mut u, 9, thinking);
        field_varint(&mut u, 10, response_out);
        field_bytes(&mut u, 11, response_id.as_bytes());
        u
    }

    fn chat_start(seconds: u64, nanos: u64) -> Vec<u8> {
        let mut ts = Vec::new();
        field_varint(&mut ts, 1, seconds);
        field_varint(&mut ts, 2, nanos);
        let mut start = Vec::new();
        field_bytes(&mut start, 4, &ts);
        start
    }

    fn chat_model_metadata(usage: &[u8], start: &[u8], model: &str) -> Vec<u8> {
        let mut m = Vec::new();
        field_bytes(&mut m, 4, usage);
        field_bytes(&mut m, 9, start);
        field_bytes(&mut m, 19, model.as_bytes());
        m
    }

    /// Top-level `gen_metadata.data`: field 1 = ChatModelMetadata, field 4 = uuid.
    fn gen_blob(cmm: &[u8], uuid: &str) -> Vec<u8> {
        let mut g = Vec::new();
        field_bytes(&mut g, 1, cmm);
        field_bytes(&mut g, 4, uuid.as_bytes());
        g
    }

    fn traj_meta_blob(uri: &str) -> Vec<u8> {
        let mut inner = Vec::new();
        field_bytes(&mut inner, 1, uri.as_bytes());
        let mut t = Vec::new();
        field_bytes(&mut t, 1, &inner);
        field_bytes(&mut t, 7, uri.as_bytes());
        t
    }

    struct Row {
        idx: i64,
        data: Vec<u8>,
    }

    fn seed_db(root: &Path, variant: &str, db_name: &str, uri: &str, traj_id: &str, rows: &[Row]) {
        seed_db_with_traj(root, variant, db_name, &traj_meta_blob(uri), traj_id, rows);
    }

    fn seed_db_with_traj(
        root: &Path,
        variant: &str,
        db_name: &str,
        traj_blob: &[u8],
        traj_id: &str,
        rows: &[Row],
    ) {
        let dir = root.join(variant).join("conversations");
        std::fs::create_dir_all(&dir).unwrap();
        let conn = Connection::open(dir.join(db_name)).unwrap();
        conn.execute_batch(
            "CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB, size INTEGER);
             CREATE TABLE trajectory_metadata_blob (id TEXT PRIMARY KEY, data BLOB);
             CREATE TABLE trajectory_meta (trajectory_id TEXT, cascade_id TEXT, \
               trajectory_type INTEGER, source INTEGER);",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO trajectory_metadata_blob (id, data) VALUES ('main', ?)",
            params![traj_blob],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO trajectory_meta (trajectory_id, cascade_id, trajectory_type, source) \
             VALUES (?, 'c', 4, 1)",
            params![traj_id],
        )
        .unwrap();
        for r in rows {
            conn.execute(
                "INSERT INTO gen_metadata (idx, data, size) VALUES (?, ?, ?)",
                params![r.idx, r.data, r.data.len() as i64],
            )
            .unwrap();
        }
    }

    /// Like [`seed_db`] but omits the `trajectory_meta` table entirely, mirroring
    /// older/partial DBs where `read_trajectory_id` returns `None` so `request_id`
    /// is `None` and dedup falls back to the content arm.
    fn seed_db_no_traj_meta(root: &Path, variant: &str, db_name: &str, uri: &str, rows: &[Row]) {
        let dir = root.join(variant).join("conversations");
        std::fs::create_dir_all(&dir).unwrap();
        let conn = Connection::open(dir.join(db_name)).unwrap();
        conn.execute_batch(
            "CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB, size INTEGER);
             CREATE TABLE trajectory_metadata_blob (id TEXT PRIMARY KEY, data BLOB);",
        )
        .unwrap();
        let blob = traj_meta_blob(uri);
        conn.execute(
            "INSERT INTO trajectory_metadata_blob (id, data) VALUES ('main', ?)",
            params![blob],
        )
        .unwrap();
        for r in rows {
            conn.execute(
                "INSERT INTO gen_metadata (idx, data, size) VALUES (?, ?, ?)",
                params![r.idx, r.data, r.data.len() as i64],
            )
            .unwrap();
        }
    }

    /// One realistic assistant generation, mirroring real-session field layout.
    fn usage_row(idx: i64, input: u64, resp: u64, think: u64, cr: u64, cw: u64, id: &str) -> Row {
        let usage = model_usage_stats(input, resp, think, cr, cw, id);
        let start = chat_start(1_782_298_884 + idx as u64, 0);
        let cmm = chat_model_metadata(&usage, &start, "gemini-3-flash-a");
        Row {
            idx,
            data: gen_blob(&cmm, &format!("uuid-{idx}")),
        }
    }

    /// ChatModelMetadata with optionally-omitted usage (f4) / start (f9) — used to
    /// exercise the missing-usage skip and the timestamp→mtime fallback branches.
    fn cmm_parts(usage: Option<&[u8]>, start: Option<&[u8]>, model: &str) -> Vec<u8> {
        let mut m = Vec::new();
        if let Some(u) = usage {
            field_bytes(&mut m, 4, u);
        }
        if let Some(s) = start {
            field_bytes(&mut m, 9, s);
        }
        field_bytes(&mut m, 19, model.as_bytes());
        m
    }

    /// trajectory_metadata_blob carrying ONLY the nested field 1→1 URI (older
    /// layout, no field 7) — exercises the fallback path in `read_project`.
    fn traj_meta_blob_field1_only(uri: &str) -> Vec<u8> {
        let mut inner = Vec::new();
        field_bytes(&mut inner, 1, uri.as_bytes());
        let mut t = Vec::new();
        field_bytes(&mut t, 1, &inner);
        t
    }

    #[test]
    fn test_read_gen_metadata_skips_unreadable_rows() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB, size INTEGER);",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO gen_metadata (idx, data, size) VALUES (0, ?, 3)",
            params![vec![1u8, 2, 3]],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO gen_metadata (idx, data, size) VALUES (1, NULL, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO gen_metadata (idx, data, size) VALUES (2, ?, 2)",
            params![vec![4u8, 5]],
        )
        .unwrap();

        assert_eq!(
            read_gen_metadata(&conn),
            vec![vec![1u8, 2, 3], vec![4u8, 5]],
            "unreadable rows are skipped; readable rows preserved in idx order"
        );
    }

    #[test]
    fn test_read_gen_metadata_caps_warnings_past_threshold() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB, size INTEGER);",
        )
        .unwrap();
        for idx in 0..7 {
            conn.execute(
                "INSERT INTO gen_metadata (idx, data, size) VALUES (?, NULL, 0)",
                params![idx],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO gen_metadata (idx, data, size) VALUES (7, ?, 2)",
            params![vec![9u8, 9]],
        )
        .unwrap();

        assert_eq!(
            read_gen_metadata(&conn),
            vec![vec![9u8, 9]],
            "all 7 unreadable rows skipped (>MAX_ROW_WARNINGS); readable row returned"
        );
    }

    #[test]
    fn test_name_and_data_dir() {
        // Do NOT mutate the process-global `GEMINI_CLI_HOME` here: it races with
        // gemini.rs::test_gemini_cli_home_env_var (cargo runs both in one test
        // binary in parallel). The override path is covered by gemini.rs and
        // discovery.rs, since `new()` resolves it through the shared
        // `discovery::first_env_dir(&["GEMINI_CLI_HOME"])`.
        let parser = AntigravityParser::with_data_dir(PathBuf::from("/tmp/toktrack-ag/.gemini"));
        assert_eq!(parser.name(), "antigravity");
        assert_eq!(parser.data_dir(), Path::new("/tmp/toktrack-ag/.gemini"));

        // `new()` only reads env (never writes), and the joined `.gemini` suffix
        // holds regardless of `GEMINI_CLI_HOME`'s value, so this is race-safe.
        assert!(AntigravityParser::new().data_dir().ends_with(".gemini"));
    }

    #[test]
    fn test_token_mapping_and_invariant() {
        let tmp = TempDir::new().unwrap();
        seed_db(
            tmp.path(),
            "antigravity-ide",
            "t.db",
            "file:///g:/Scripts/proj",
            "traj-1",
            &[usage_row(1, 4626, 1474, 577, 12208, 0, "resp-a")],
        );
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let entries = parser.parse_all().unwrap();

        assert_eq!(entries.len(), 1);
        let e = &entries[0];
        assert_eq!(e.model.as_deref(), Some("gemini-3-flash-a"));
        assert_eq!(e.input_tokens, 4626);
        assert_eq!(e.output_tokens, 1474); // response_output_tokens (visible only)
        assert_eq!(e.reasoning_tokens, 577); // thinking_output_tokens
        assert_eq!(e.cache_read_tokens, 12208);
        assert_eq!(e.cache_creation_tokens, 0);
        assert_eq!(e.total_tokens(), 18885);
        assert_eq!(e.source.as_deref(), Some("antigravity"));
        assert_eq!(e.message_id.as_deref(), Some("resp-a"));
        assert_eq!(e.request_id.as_deref(), Some("traj-1"));
        assert_eq!(e.project.as_deref(), Some("g:/Scripts/proj"));
        assert_eq!(e.timestamp.timestamp(), 1_782_298_885);

        // Invariant the test name claims: ModelUsageStats.output_tokens (f3) ==
        // thinking_output_tokens (f9) + response_output_tokens (f10). We expose
        // those two as reasoning_tokens and output_tokens, so their sum must
        // reconcile with the upstream aggregate — guards a future split that
        // could double-count or drop reasoning. (Asserted here, not via a
        // debug_assert in decode_entry, to preserve the skip-never-panic
        // contract on untrusted blobs.)
        let usage = model_usage_stats(4626, 1474, 577, 12208, 0, "resp-a");
        assert_eq!(
            proto::varint(&usage, 3),
            Some(e.output_tokens + e.reasoning_tokens)
        );
    }

    #[test]
    fn test_cache_write_mapped() {
        let tmp = TempDir::new().unwrap();
        seed_db(
            tmp.path(),
            "antigravity-ide",
            "t.db",
            "file:///work/x",
            "traj-1",
            &[usage_row(1, 100, 50, 10, 0, 77, "r")],
        );
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let entries = parser.parse_all().unwrap();
        assert_eq!(entries[0].cache_creation_tokens, 77);
        assert_eq!(entries[0].project.as_deref(), Some("/work/x"));
    }

    #[test]
    fn test_zero_token_rows_skipped() {
        let tmp = TempDir::new().unwrap();
        seed_db(
            tmp.path(),
            "antigravity-ide",
            "t.db",
            "file:///work/x",
            "traj-1",
            &[
                usage_row(1, 0, 0, 0, 0, 0, "zero"),
                usage_row(2, 10, 5, 0, 0, 0, "real"),
            ],
        );
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let entries = parser.parse_all().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].message_id.as_deref(), Some("real"));
    }

    #[test]
    fn test_malformed_blob_skipped_good_kept() {
        let tmp = TempDir::new().unwrap();
        seed_db(
            tmp.path(),
            "antigravity-ide",
            "t.db",
            "file:///work/x",
            "traj-1",
            &[
                Row {
                    idx: 1,
                    data: vec![0xff, 0xff, 0xff], // not valid protobuf
                },
                usage_row(2, 10, 5, 0, 0, 0, "good"),
            ],
        );
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let entries = parser.parse_all().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].message_id.as_deref(), Some("good"));
    }

    #[test]
    fn test_open_failure_returns_empty() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path().join("antigravity-ide").join("conversations");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("bad.db"), b"not a sqlite file").unwrap();
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let entries = parser.parse_all().unwrap();
        assert!(entries.is_empty());
    }

    #[test]
    fn test_collect_files_finds_ide_and_cli() {
        let tmp = TempDir::new().unwrap();
        seed_db(
            tmp.path(),
            "antigravity-ide",
            "ide.db",
            "file:///work/x",
            "traj-ide",
            &[usage_row(1, 10, 5, 0, 0, 0, "i")],
        );
        seed_db(
            tmp.path(),
            "antigravity-cli",
            "cli.db",
            "file:///work/y",
            "traj-cli",
            &[usage_row(1, 10, 5, 0, 0, 0, "c")],
        );
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let files = parser.collect_files();
        assert_eq!(files.len(), 2, "got: {files:?}");
        assert!(files.iter().any(|f| f.to_string_lossy().contains("ide")));
        assert!(files.iter().any(|f| f.to_string_lossy().contains("cli")));
    }

    #[test]
    fn test_collect_files_finds_current_ide_layout() {
        // Newer Antigravity IDE builds store conversation DBs directly under
        // `~/.gemini/antigravity/conversations/`.
        let tmp = TempDir::new().unwrap();
        seed_db(
            tmp.path(),
            "antigravity",
            "current.db",
            "file:///work/z",
            "traj-current",
            &[usage_row(1, 10, 5, 0, 0, 0, "z")],
        );
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let files = parser.collect_files();
        assert_eq!(files.len(), 1, "got: {files:?}");
        assert_eq!(parser.parse_all().unwrap().len(), 1);
    }

    #[test]
    fn test_parse_all_aggregates_and_dedups() {
        let tmp = TempDir::new().unwrap();
        seed_db(
            tmp.path(),
            "antigravity-ide",
            "ide.db",
            "file:///work/x",
            "traj-ide",
            &[
                usage_row(1, 10, 5, 0, 0, 0, "a"),
                usage_row(2, 20, 7, 0, 0, 0, "b"),
            ],
        );
        seed_db(
            tmp.path(),
            "antigravity-cli",
            "cli.db",
            "file:///work/y",
            "traj-cli",
            &[usage_row(1, 30, 9, 0, 0, 0, "c")],
        );
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let entries = parser.parse_all().unwrap();
        assert_eq!(entries.len(), 3);
        assert!(entries
            .iter()
            .all(|e| e.source.as_deref() == Some("antigravity")));
    }

    #[test]
    fn test_dedup_same_response_id_within_db_collapses() {
        // Two rows in ONE DB sharing a response_id have the same dedup key
        // (response_id:trajectory_id, since trajectory_id is constant per DB),
        // so they collapse to a single entry.
        let tmp = TempDir::new().unwrap();
        seed_db(
            tmp.path(),
            "antigravity-ide",
            "t.db",
            "file:///work/x",
            "traj-1",
            &[
                usage_row(1, 10, 5, 0, 0, 0, "dup"),
                usage_row(2, 20, 7, 0, 0, 0, "dup"),
            ],
        );
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        assert_eq!(parser.parse_all().unwrap().len(), 1);
    }

    #[test]
    fn test_same_response_id_across_ide_and_cli_both_survive() {
        // The same response_id in two DBs with DIFFERENT trajectory_ids yields
        // distinct dedup keys, so both are kept. Pins the intended cross-source
        // behavior so a future trajectory_id change can't silently collapse them.
        let tmp = TempDir::new().unwrap();
        seed_db(
            tmp.path(),
            "antigravity-ide",
            "ide.db",
            "file:///work/x",
            "traj-ide",
            &[usage_row(1, 10, 5, 0, 0, 0, "same")],
        );
        seed_db(
            tmp.path(),
            "antigravity-cli",
            "cli.db",
            "file:///work/y",
            "traj-cli",
            &[usage_row(1, 10, 5, 0, 0, 0, "same")],
        );
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        assert_eq!(parser.parse_all().unwrap().len(), 2);
    }

    #[test]
    fn test_missing_trajectory_meta_falls_back_to_content_dedup() {
        // No `trajectory_meta` table => `request_id` is `None` for every row, so
        // dedup uses the content arm (`response_id:model:input:output`). Two such
        // DBs with distinct response_ids both survive. (Two trajectory_meta-less
        // DBs sharing a response_id AND identical counts would collapse cross-DB,
        // but that is a non-issue in practice: response_ids are server-issued UUIDs.)
        let tmp = TempDir::new().unwrap();
        seed_db_no_traj_meta(
            tmp.path(),
            "antigravity-ide",
            "ide.db",
            "file:///work/x",
            &[usage_row(1, 10, 5, 0, 0, 0, "r1")],
        );
        seed_db_no_traj_meta(
            tmp.path(),
            "antigravity-cli",
            "cli.db",
            "file:///work/y",
            &[usage_row(1, 10, 5, 0, 0, 0, "r2")],
        );
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        assert_eq!(parser.parse_all().unwrap().len(), 2);
    }

    #[test]
    fn test_missing_usage_submessage_skipped() {
        let tmp = TempDir::new().unwrap();
        let start = chat_start(1_782_298_900, 0);
        let no_usage = cmm_parts(None, Some(&start), "gemini-3-flash-a");
        seed_db(
            tmp.path(),
            "antigravity-ide",
            "t.db",
            "file:///work/x",
            "traj-1",
            &[
                Row {
                    idx: 1,
                    data: gen_blob(&no_usage, "uuid-1"),
                },
                usage_row(2, 10, 5, 0, 0, 0, "good"),
            ],
        );
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let entries = parser.parse_all().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].message_id.as_deref(), Some("good"));
    }

    #[test]
    fn test_missing_timestamp_falls_back_to_file_mtime() {
        let tmp = TempDir::new().unwrap();
        let usage = model_usage_stats(10, 5, 0, 0, 0, "r");
        let no_start = cmm_parts(Some(&usage), None, "gemini-3-flash-a");
        seed_db(
            tmp.path(),
            "antigravity-ide",
            "t.db",
            "file:///work/x",
            "traj-1",
            &[Row {
                idx: 1,
                data: gen_blob(&no_start, "uuid-1"),
            }],
        );
        let db = tmp
            .path()
            .join("antigravity-ide")
            .join("conversations")
            .join("t.db");
        let mtime_secs = std::fs::metadata(&db)
            .unwrap()
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let entries = parser.parse_all().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].timestamp.timestamp(), mtime_secs);
    }

    #[test]
    fn test_project_resolves_via_field1_fallback() {
        let tmp = TempDir::new().unwrap();
        seed_db_with_traj(
            tmp.path(),
            "antigravity-ide",
            "t.db",
            &traj_meta_blob_field1_only("file:///g:/Scripts/proj"),
            "traj-1",
            &[usage_row(1, 10, 5, 0, 0, 0, "r")],
        );
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let entries = parser.parse_all().unwrap();
        assert_eq!(entries[0].project.as_deref(), Some("g:/Scripts/proj"));
    }

    #[test]
    fn test_missing_model_maps_by_timestamp() {
        let test_cases = vec![
            (1740000000, "gemini-2.0-flash"),
            (1750000000, "gemini-2.5-flash"),
            (1782298900, "gemini-3.5-flash"),
        ];

        for (secs, expected_model) in test_cases {
            let tmp = TempDir::new().unwrap();
            let usage = model_usage_stats(10, 5, 0, 0, 0, "r");
            let start = chat_start(secs as u64, 0);
            let mut cmm = Vec::new();
            field_bytes(&mut cmm, 4, &usage);
            field_bytes(&mut cmm, 9, &start);
            seed_db(
                tmp.path(),
                "antigravity-ide",
                "t.db",
                "file:///work/x",
                "traj-1",
                &[Row {
                    idx: 1,
                    data: gen_blob(&cmm, "uuid-1"),
                }],
            );
            let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
            let entries = parser.parse_all().unwrap();
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].model.as_deref(), Some(expected_model));
        }
    }

    #[test]
    fn test_resolve_gemini_default_boundaries() {
        assert_eq!(resolve_gemini_default(1742860799), "gemini-2.0-flash"); // 1s before 2025-03-25
        assert_eq!(resolve_gemini_default(1742860800), "gemini-2.5-flash"); // exactly 2025-03-25
        assert_eq!(resolve_gemini_default(1779148799), "gemini-2.5-flash"); // 1s before 2026-05-19
        assert_eq!(resolve_gemini_default(1779148800), "gemini-3.5-flash"); // exactly 2026-05-19
    }

    #[test]
    fn test_oversized_token_varints_do_not_panic() {
        let tmp = TempDir::new().unwrap();
        // Build the usage blob directly (model_usage_stats would overflow its own
        // f3 = thinking + response computation with MAX inputs).
        let mut usage = Vec::new();
        field_varint(&mut usage, 2, u64::MAX); // input
        field_varint(&mut usage, 10, u64::MAX); // response output
        field_varint(&mut usage, 5, u64::MAX); // cache read
        field_bytes(&mut usage, 11, b"big");
        let cmm = chat_model_metadata(&usage, &chat_start(1_782_298_900, 0), "gemini-3-flash-a");
        seed_db(
            tmp.path(),
            "antigravity-ide",
            "t.db",
            "file:///work/x",
            "traj-1",
            &[Row {
                idx: 1,
                data: gen_blob(&cmm, "uuid-1"),
            }],
        );
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let entries = parser.parse_all().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].input_tokens, u64::MAX);
    }

    /// agy 1.5.12+ layout: no `chat_start_metadata.created_at`, but the
    /// generation's `custom_metadata` (f20) carries `last_step_index`.
    fn gen_row_with_last_step(idx: i64, last_step_index: u64, response_id: &str) -> Row {
        let usage = model_usage_stats(100, 20, 5, 0, 0, response_id);
        let mut start = Vec::new();
        field_varint(&mut start, 2, u64::MAX); // checkpoint_index = -1, as in real 1.5.12 rows
        let mut cmm = Vec::new();
        field_bytes(&mut cmm, 4, &usage);
        field_bytes(&mut cmm, 9, &start);
        field_bytes(&mut cmm, 19, b"gemini-4-neon");
        for (k, v) in [
            ("trajectory_id", "traj-1".to_string()),
            ("last_step_index", last_step_index.to_string()),
        ] {
            let mut entry = Vec::new();
            field_bytes(&mut entry, 1, k.as_bytes());
            field_bytes(&mut entry, 2, v.as_bytes());
            field_bytes(&mut cmm, 20, &entry);
        }
        Row {
            idx,
            data: gen_blob(&cmm, &format!("uuid-{idx}")),
        }
    }

    /// Add a `steps` table whose rows carry `CortexStepMetadata.created_at` (f1).
    fn seed_steps(db: &Path, steps: &[(i64, u64)]) {
        let conn = Connection::open(db).unwrap();
        conn.execute_batch(
            "CREATE TABLE steps (idx INTEGER PRIMARY KEY, step_type INTEGER NOT NULL DEFAULT 0, \
               metadata BLOB);",
        )
        .unwrap();
        for (idx, secs) in steps {
            let mut ts = Vec::new();
            field_varint(&mut ts, 1, *secs);
            let mut meta = Vec::new();
            field_bytes(&mut meta, 1, &ts);
            conn.execute(
                "INSERT INTO steps (idx, metadata) VALUES (?, ?)",
                params![idx, meta],
            )
            .unwrap();
        }
    }

    fn conv_db(root: &Path, variant: &str, name: &str) -> PathBuf {
        root.join(variant).join("conversations").join(name)
    }

    #[test]
    fn test_timestamp_from_response_step_when_created_at_missing() {
        let tmp = TempDir::new().unwrap();
        seed_db(
            tmp.path(),
            "antigravity-cli",
            "t.db",
            "file:///work/x",
            "traj-1",
            &[
                gen_row_with_last_step(0, 0, "r0"),
                gen_row_with_last_step(1, 3, "r1"),
            ],
        );
        // Step N is the input the generation saw; step N+1 is its response.
        seed_steps(
            &conv_db(tmp.path(), "antigravity-cli", "t.db"),
            &[
                (0, 1_795_000_000),
                (1, 1_795_000_010),
                (3, 1_795_086_000),
                (4, 1_795_086_400),
            ],
        );
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let mut entries = parser.parse_all().unwrap();
        entries.sort_by_key(|e| e.timestamp);
        let secs: Vec<i64> = entries.iter().map(|e| e.timestamp.timestamp()).collect();
        assert_eq!(secs, vec![1_795_000_010, 1_795_086_400]);
    }

    #[test]
    fn test_timestamp_falls_back_to_last_step_when_response_step_missing() {
        let tmp = TempDir::new().unwrap();
        seed_db(
            tmp.path(),
            "antigravity-cli",
            "t.db",
            "file:///work/x",
            "traj-1",
            &[gen_row_with_last_step(0, 7, "r0")],
        );
        seed_steps(
            &conv_db(tmp.path(), "antigravity-cli", "t.db"),
            &[(7, 1_795_100_000)],
        );
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let entries = parser.parse_all().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].timestamp.timestamp(), 1_795_100_000);
    }

    #[test]
    fn test_last_step_index_without_steps_table_falls_back_to_mtime() {
        let tmp = TempDir::new().unwrap();
        seed_db(
            tmp.path(),
            "antigravity-cli",
            "t.db",
            "file:///work/x",
            "traj-1",
            &[gen_row_with_last_step(0, 3, "r0")],
        );
        let db = conv_db(tmp.path(), "antigravity-cli", "t.db");
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let entries = parser.parse_all().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].timestamp, file_mtime(&db));
    }

    #[test]
    fn test_legacy_created_at_wins_over_steps() {
        let tmp = TempDir::new().unwrap();
        // usage_row carries chat_start.created_at = 1_782_298_884 + idx.
        seed_db(
            tmp.path(),
            "antigravity-ide",
            "t.db",
            "file:///work/x",
            "traj-1",
            &[usage_row(1, 10, 5, 0, 0, 0, "r")],
        );
        seed_steps(
            &conv_db(tmp.path(), "antigravity-ide", "t.db"),
            &[(0, 1_795_000_000), (1, 1_795_000_000), (2, 1_795_000_000)],
        );
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let entries = parser.parse_all().unwrap();
        assert_eq!(entries[0].timestamp.timestamp(), 1_782_298_885);
    }

    #[test]
    fn test_recent_files_counts_wal_mtime() {
        use std::time::{Duration, SystemTime};
        let tmp = TempDir::new().unwrap();
        for name in ["live.db", "idle.db"] {
            seed_db(
                tmp.path(),
                "antigravity-cli",
                name,
                "file:///work/x",
                &format!("traj-{name}"),
                &[usage_row(1, 10, 5, 0, 0, 0, name)],
            );
        }
        let old = SystemTime::now() - Duration::from_secs(10 * 86_400);
        let set_mtime = |p: &Path, t: SystemTime| {
            std::fs::OpenOptions::new()
                .write(true)
                .open(p)
                .unwrap()
                .set_modified(t)
                .unwrap();
        };
        // Both DB files were last checkpointed long ago; only `live` has a fresh WAL.
        for name in ["live.db", "idle.db"] {
            set_mtime(&conv_db(tmp.path(), "antigravity-cli", name), old);
        }
        let live_wal = conv_db(tmp.path(), "antigravity-cli", "live.db-wal");
        std::fs::write(&live_wal, b"").unwrap();
        let idle_wal = conv_db(tmp.path(), "antigravity-cli", "idle.db-wal");
        std::fs::write(&idle_wal, b"").unwrap();
        set_mtime(&idle_wal, old);

        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let since = SystemTime::now() - Duration::from_secs(86_400);
        let entries = parser.parse_recent_files(since).unwrap();
        let ids: Vec<_> = entries
            .iter()
            .filter_map(|e| e.message_id.clone())
            .collect();
        assert_eq!(ids, vec!["live.db".to_string()]);
    }

    #[test]
    fn test_collect_files_finds_acp_and_other_antigravity_variants_only() {
        let tmp = TempDir::new().unwrap();
        for dir in [
            "antigravity-acp",
            "antigravity-future",
            "tmp",
            "other-antigravity",
        ] {
            seed_db(
                tmp.path(),
                dir,
                "session.db",
                "file:///work/x",
                &format!("traj-{dir}"),
                &[usage_row(1, 10, 5, 0, 0, 0, dir)],
            );
        }
        let parser = AntigravityParser::with_data_dir(tmp.path().to_path_buf());
        let mut files = parser.collect_files();
        files.sort();
        let mut expected = vec![
            conv_db(tmp.path(), "antigravity-acp", "session.db"),
            conv_db(tmp.path(), "antigravity-future", "session.db"),
        ];
        expected.sort();
        assert_eq!(files, expected);
    }

    #[test]
    fn test_with_data_dirs_scans_primary_and_extra_roots() {
        let primary = TempDir::new().unwrap();
        let extra_one = TempDir::new().unwrap();
        let extra_two = TempDir::new().unwrap();
        let missing = extra_two.path().join("does-not-exist");

        seed_db(
            primary.path(),
            "antigravity-cli",
            "main.db",
            "file:///work/main",
            "traj-main",
            &[usage_row(1, 10, 5, 0, 0, 0, "main")],
        );
        seed_db(
            extra_one.path(),
            "antigravity-acp",
            "acp1.db",
            "file:///work/acp1",
            "traj-acp1",
            &[usage_row(1, 20, 6, 0, 0, 0, "acp1")],
        );
        seed_db(
            extra_two.path(),
            "antigravity",
            "acp2.db",
            "file:///work/acp2",
            "traj-acp2",
            &[usage_row(1, 30, 7, 0, 0, 0, "acp2")],
        );

        let parser = AntigravityParser::with_data_dirs(
            primary.path().to_path_buf(),
            vec![
                extra_one.path().to_path_buf(),
                extra_two.path().to_path_buf(),
                missing,
            ],
        );
        assert_eq!(parser.data_dir(), primary.path());
        assert_eq!(parser.collect_files().len(), 3);

        let mut ids: Vec<_> = parser
            .parse_all()
            .unwrap()
            .into_iter()
            .filter_map(|e| e.message_id)
            .collect();
        ids.sort();
        assert_eq!(ids, vec!["acp1", "acp2", "main"]);
    }

    #[test]
    fn test_with_data_dirs_works_when_primary_dir_missing() {
        let tmp = TempDir::new().unwrap();
        let missing_primary = tmp.path().join("missing-gemini");
        let extra = TempDir::new().unwrap();
        seed_db(
            extra.path(),
            "antigravity-acp",
            "only.db",
            "file:///work/acp",
            "traj-only",
            &[usage_row(1, 15, 5, 0, 0, 0, "only")],
        );

        let parser =
            AntigravityParser::with_data_dirs(missing_primary, vec![extra.path().to_path_buf()]);
        assert_eq!(parser.collect_files().len(), 1);
        assert_eq!(parser.parse_all().unwrap().len(), 1);
    }

    #[test]
    fn test_with_data_dirs_dedups_repeated_roots() {
        let primary = TempDir::new().unwrap();
        let extra = TempDir::new().unwrap();
        seed_db(
            primary.path(),
            "antigravity",
            "p.db",
            "file:///work/p",
            "traj-p",
            &[usage_row(1, 10, 5, 0, 0, 0, "p")],
        );
        seed_db(
            extra.path(),
            "antigravity-acp",
            "e.db",
            "file:///work/e",
            "traj-e",
            &[usage_row(1, 10, 5, 0, 0, 0, "e")],
        );

        let parser = AntigravityParser::with_data_dirs(
            primary.path().to_path_buf(),
            vec![
                primary.path().to_path_buf(),
                extra.path().to_path_buf(),
                extra.path().to_path_buf(),
            ],
        );
        assert_eq!(parser.collect_files().len(), 2);
    }

    #[test]
    fn test_recent_files_counts_wal_mtime_for_acp_and_extra_root() {
        use std::time::{Duration, SystemTime};
        let primary = TempDir::new().unwrap();
        let extra = TempDir::new().unwrap();
        let old = SystemTime::now() - Duration::from_secs(10 * 86_400);
        let set_mtime = |p: &Path, t: SystemTime| {
            std::fs::OpenOptions::new()
                .write(true)
                .open(p)
                .unwrap()
                .set_modified(t)
                .unwrap();
        };

        for (root, live, idle) in [
            (primary.path(), "live-acp.db", "idle-acp.db"),
            (extra.path(), "live-extra.db", "idle-extra.db"),
        ] {
            for name in [live, idle] {
                seed_db(
                    root,
                    "antigravity-acp",
                    name,
                    "file:///work/x",
                    &format!("traj-{name}"),
                    &[usage_row(1, 10, 5, 0, 0, 0, name)],
                );
                set_mtime(&conv_db(root, "antigravity-acp", name), old);
            }
            std::fs::write(
                conv_db(root, "antigravity-acp", &format!("{live}-wal")),
                b"",
            )
            .unwrap();
            let idle_wal = conv_db(root, "antigravity-acp", &format!("{idle}-wal"));
            std::fs::write(&idle_wal, b"").unwrap();
            set_mtime(&idle_wal, old);
        }

        let parser = AntigravityParser::with_data_dirs(
            primary.path().to_path_buf(),
            vec![extra.path().to_path_buf()],
        );
        let since = SystemTime::now() - Duration::from_secs(86_400);
        let mut ids: Vec<_> = parser
            .parse_recent_files(since)
            .unwrap()
            .into_iter()
            .filter_map(|e| e.message_id)
            .collect();
        ids.sort();
        assert_eq!(ids, vec!["live-acp.db", "live-extra.db"]);
    }

    #[test]
    fn test_new_reads_antigravity_gemini_dirs_env() {
        struct EnvGuard {
            key: &'static str,
            prev: Option<std::ffi::OsString>,
        }
        impl Drop for EnvGuard {
            fn drop(&mut self) {
                match &self.prev {
                    Some(v) => std::env::set_var(self.key, v),
                    None => std::env::remove_var(self.key),
                }
            }
        }

        let extra = TempDir::new().unwrap();
        let expected = conv_db(extra.path(), "antigravity-acp", "from-env.db");
        seed_db(
            extra.path(),
            "antigravity-acp",
            "from-env.db",
            "file:///work/env",
            "traj-env",
            &[usage_row(1, 10, 5, 0, 0, 0, "from-env")],
        );

        let _guard = EnvGuard {
            key: "ANTIGRAVITY_GEMINI_DIRS",
            prev: std::env::var_os("ANTIGRAVITY_GEMINI_DIRS"),
        };
        std::env::set_var("ANTIGRAVITY_GEMINI_DIRS", extra.path());

        let files = AntigravityParser::new().collect_files();
        assert!(
            files.contains(&expected),
            "expected {expected:?} in {files:?}"
        );
    }

    #[test]
    fn test_counts_checkpoint_steps_once() {
        const MODEL: u64 = 1532;
        let with_model = |input, id| {
            let mut usage = model_usage_stats(input, 20, 5, 300, 0, id);
            field_varint(&mut usage, 1, MODEL);
            usage
        };
        let tmp = TempDir::new().unwrap();
        let cmm = chat_model_metadata(
            &with_model(100, "gen"),
            &chat_start(1_795_000_000, 0),
            "gemini-4-neon",
        );
        seed_db(
            tmp.path(),
            "antigravity-acp",
            "t.db",
            "file:///work/x",
            "traj-1",
            &[Row {
                idx: 0,
                data: gen_blob(&cmm, "uuid-0"),
            }],
        );
        let db = conv_db(tmp.path(), "antigravity-acp", "t.db");
        seed_steps(&db, &[]);
        let conn = Connection::open(&db).unwrap();
        // Ordinary steps repeat their generation's usage; only checkpoint steps
        // (type 23) can hold a call that `gen_metadata` lacks.
        for (idx, step_type, usage) in [
            (1, 15, with_model(999, "ordinary")),
            (2, 23, with_model(100, "gen")),
            (3, 23, with_model(8_000, "checkpoint")),
            // No model enum: counted under the default model.
            (4, 23, model_usage_stats(50, 1, 0, 0, 0, "unnamed")),
        ] {
            let mut ts = Vec::new();
            field_varint(&mut ts, 1, 1_795_000_100);
            let mut meta = Vec::new();
            field_bytes(&mut meta, 1, &ts);
            field_bytes(&mut meta, 9, &usage);
            conn.execute(
                "INSERT INTO steps (idx, step_type, metadata) VALUES (?, ?, ?)",
                params![idx, step_type, meta],
            )
            .unwrap();
        }
        drop(conn);

        let entries = AntigravityParser::with_data_dir(tmp.path().to_path_buf())
            .parse_all()
            .unwrap();
        let inputs: Vec<u64> = entries.iter().map(|e| e.input_tokens).collect();
        assert_eq!(inputs, [100, 8_000, 50]);
        let checkpoint = &entries[1];
        assert_eq!(checkpoint.total_tokens(), 8_325);
        assert_eq!(checkpoint.timestamp.timestamp(), 1_795_000_100);
        // Steps store only a model enum; a generation with the same one names it.
        assert_eq!(checkpoint.model.as_deref(), Some("gemini-4-neon"));
        assert_eq!(checkpoint.project.as_deref(), Some("/work/x"));
    }
}

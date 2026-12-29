//! Resumable reading of append-only session logs.
//!
//! For each file, the state of its parser and how many bytes led to it are
//! kept, so the next run reads only what was added.

use crate::types::{Result, ToktrackError};
use fs2::FileExt;
use rayon::prelude::*;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::hash::{DefaultHasher, Hasher};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::{read_line, strip_line_ending, LOG_BUFFER_SIZE};

/// Where one source's reading progress lives, and the key it must have been
/// saved under to be used.
#[derive(Clone)]
pub struct ProgressFile {
    pub path: PathBuf,
    pub key: String,
    /// Held while writing `path`.
    pub lock: PathBuf,
}

/// What a parser knows after the lines of one file it has read so far.
pub(super) trait FileState:
    Default + Clone + Serialize + DeserializeOwned + Send + Sync
{
    /// The state of a file before its first line.
    fn start(_path: &Path) -> Self {
        Self::default()
    }

    /// Whether a state kept from an earlier run still holds, given the state
    /// the file would start with now.
    fn still_holds(&self, _start: &Self) -> bool {
        true
    }

    /// A decompressing reader, for a file that is never appended to.
    fn open_compressed(_path: &Path) -> Option<io::Result<Box<dyn BufRead>>> {
        None
    }

    /// Take in one line, given without its line ending.
    fn apply_line(&mut self, line: &mut Vec<u8>);

    /// Drop what need not be stored.
    fn compact(&mut self) {}
}

#[derive(Serialize, Deserialize)]
struct Header {
    key: String,
}

#[derive(Serialize, Deserialize)]
struct FileProgress<S> {
    path: String,
    /// Bytes `state` covers: always just after a line ending, or the whole of
    /// a compressed file.
    offset: u64,
    modified: SystemTime,
    /// Hash of the bytes just before `offset`, to tell an append from a rewrite.
    tail_hash: u64,
    state: S,
}

struct FileRead<S> {
    progress: FileProgress<S>,
    /// Whether the next run can resume from `progress`.
    keep: bool,
    /// The state including a last line that has no ending yet.
    with_unfinished: Option<S>,
    /// Bytes a later run would not have to read again if this one saved.
    new_bytes: u64,
}

impl<S> FileRead<S> {
    fn state(&self) -> &S {
        self.with_unfinished
            .as_ref()
            .unwrap_or(&self.progress.state)
    }

    fn into_state(self) -> S {
        self.with_unfinished.unwrap_or(self.progress.state)
    }
}

const TAIL_LEN: usize = 4096;

/// The last `TAIL_LEN` bytes of those the progress covers, taken from what was
/// parsed: reading them back from the file could pick up a rewrite made in the
/// meantime and vouch for a state that never saw it.
struct Tail(VecDeque<u8>);

impl Tail {
    fn new() -> Self {
        Self(VecDeque::with_capacity(TAIL_LEN))
    }

    /// The bytes just before `offset`, leaving `file` positioned at `offset`.
    fn before(file: &mut File, offset: u64) -> io::Result<Self> {
        let len = offset.min(TAIL_LEN as u64);
        file.seek(SeekFrom::Start(offset - len))?;
        let mut tail = vec![0; len as usize];
        file.read_exact(&mut tail)?;
        Ok(Self(tail.into()))
    }

    fn push(&mut self, bytes: &[u8]) {
        let bytes = &bytes[bytes.len().saturating_sub(TAIL_LEN)..];
        let excess = (self.0.len() + bytes.len()).saturating_sub(TAIL_LEN);
        self.0.drain(..excess);
        self.0.extend(bytes);
    }

    /// A toolchain that hashes differently only costs a full read.
    fn hash(&mut self) -> u64 {
        let mut hasher = DefaultHasher::new();
        hasher.write(self.0.make_contiguous());
        hasher.finish()
    }
}

/// Read one file, continuing from `previous` when it still describes the file.
/// Without `persist` nothing is prepared for a later run.
fn read_file<S: FileState>(
    path: &Path,
    previous: Option<FileProgress<S>>,
    persist: bool,
) -> io::Result<FileRead<S>> {
    // Taken before opening, so a write during the read shows up next run.
    let metadata = fs::metadata(path)?;
    let len = metadata.len();
    let modified = metadata.modified().ok();
    let name = path.to_str().filter(|_| persist && modified.is_some());
    let keep = name.is_some();
    let name = name.unwrap_or_default().to_string();
    let modified = modified.unwrap_or(SystemTime::UNIX_EPOCH);

    let start = S::start(path);
    let mut previous = previous.filter(|p| keep && p.state.still_holds(&start));
    if let Some(progress) = previous.take_if(|p| p.offset == len && p.modified == modified) {
        return Ok(FileRead {
            progress,
            keep,
            with_unfinished: None,
            new_bytes: 0,
        });
    }

    let mut line = Vec::new();
    if let Some(reader) = S::open_compressed(path) {
        let mut reader = reader?;
        let mut state = start;
        while read_line(&mut reader, &mut line)? {
            strip_line_ending(&mut line);
            state.apply_line(&mut line);
        }
        if keep {
            state.compact();
        }
        return Ok(FileRead {
            progress: FileProgress {
                path: name,
                offset: len,
                modified,
                tail_hash: 0,
                state,
            },
            keep,
            with_unfinished: None,
            new_bytes: len,
        });
    }

    let mut file = File::open(path)?;
    let resumed = previous.filter(|p| len >= p.offset).and_then(|p| {
        let mut tail = Tail::before(&mut file, p.offset).ok()?;
        (tail.hash() == p.tail_hash).then_some((p, tail))
    });
    let restarted = resumed.is_none();
    let (mut state, from, mut tail) = match resumed {
        Some((p, tail)) => (p.state, p.offset, tail),
        None => (start, 0, Tail::new()),
    };
    file.seek(SeekFrom::Start(from))?;

    let mut reader = BufReader::with_capacity(LOG_BUFFER_SIZE, file);
    let mut offset = from;
    let mut unfinished = false;
    while read_line(&mut reader, &mut line)? {
        // A last line without an ending may still be being written, so it must
        // not become part of what is kept.
        if keep {
            if !line.ends_with(b"\n") {
                unfinished = true;
                break;
            }
            tail.push(&line);
        }
        offset += line.len() as u64;
        strip_line_ending(&mut line);
        state.apply_line(&mut line);
    }

    if keep && offset != from {
        state.compact();
    }
    let with_unfinished = unfinished.then(|| {
        let mut state = state.clone();
        state.apply_line(&mut line);
        state
    });

    Ok(FileRead {
        progress: FileProgress {
            path: name,
            offset,
            modified,
            tail_hash: tail.hash(),
            state,
        },
        keep,
        with_unfinished,
        new_bytes: match (keep, restarted) {
            (false, _) => 0,
            (true, true) => len,
            (true, false) => offset - from,
        },
    })
}

/// Read one file from its first byte.
pub(super) fn read_whole<S: FileState>(path: &Path) -> Result<S> {
    read_file(path, None, false)
        .map(FileRead::into_state)
        .map_err(ToktrackError::Io)
}

/// The progress loaded for one source and that of the files read in this run.
pub(super) struct ProgressStore<S> {
    /// None keeps nothing between runs.
    file: Option<ProgressFile>,
    previous: HashMap<String, FileProgress<S>>,
    /// Size of the progress file `previous` came from, 0 if none could be used.
    loaded_size: u64,
    reads: Vec<FileRead<S>>,
}

impl<S: FileState> ProgressStore<S> {
    pub fn in_memory() -> Self {
        Self {
            file: None,
            previous: HashMap::new(),
            loaded_size: 0,
            reads: Vec::new(),
        }
    }

    /// Progress that cannot be used is not an error: the files are read whole.
    pub fn load(file: &ProgressFile) -> Self {
        let (previous, loaded_size) = load(file);
        Self {
            file: Some(file.clone()),
            previous,
            loaded_size,
            reads: Vec::new(),
        }
    }

    /// Read `files` in parallel. Returns the states of those that could be
    /// read, in the order given.
    pub fn read(&mut self, files: &[PathBuf]) -> impl Iterator<Item = &S> {
        let persist = self.file.is_some();
        let jobs: Vec<_> = files
            .iter()
            .map(|path| {
                let previous = path.to_str().and_then(|p| self.previous.remove(p));
                (path, previous)
            })
            .collect();
        let reads: Vec<_> = jobs
            .into_par_iter()
            .filter_map(|(path, previous)| {
                read_file(path, previous, persist)
                    .map_err(|e| {
                        eprintln!(
                            "[toktrack] Warning: Failed to parse {:?}: {}",
                            path,
                            ToktrackError::Io(e)
                        );
                    })
                    .ok()
            })
            .collect();

        let first = self.reads.len();
        self.reads.extend(reads);
        self.reads[first..].iter().map(FileRead::state)
    }

    /// Save if it pays and hand over the states of all files read, in order.
    pub fn finish(self) -> Vec<S> {
        // What was saved before stays valid, so there is no need to keep it
        // current: a run saves only when reading its new bytes again would cost
        // more than writing the file, whose size is taken from the last one. Or
        // when most of the file is about logs that have left the window: every
        // start would load them, and their size would put off the next save.
        let new_bytes: u64 = self.reads.iter().map(|read| read.new_bytes).sum();
        let pays = new_bytes > 0 && new_bytes >= self.loaded_size;
        let mostly_unused = self.previous.len() > self.reads.len();
        if pays || mostly_unused {
            if let Some(file) = &self.file {
                // A failure is not reported: the next start is only slower, and
                // a warning on every start would help nobody.
                let _ = save(file, &self.reads);
            }
        }
        self.reads.into_iter().map(FileRead::into_state).collect()
    }
}

/// One JSON document per line, so that lines parse in parallel and a damaged
/// one costs only its file. Returns the progress and the size of the file it
/// came from, both empty when the file cannot be used.
fn load<S: FileState>(file: &ProgressFile) -> (HashMap<String, FileProgress<S>>, u64) {
    let unusable = || (HashMap::new(), 0);
    let Ok(mut bytes) = fs::read(&file.path) else {
        return unusable();
    };
    let size = bytes.len() as u64;
    let Some(end) = bytes.iter().position(|b| *b == b'\n') else {
        return unusable();
    };
    let (header, lines) = bytes.split_at_mut(end);
    if !simd_json::from_slice::<Header>(header).is_ok_and(|h| h.key == file.key) {
        return unusable();
    }
    let progress = lines
        .par_split_mut(|b| *b == b'\n')
        .filter_map(|line| simd_json::from_slice::<FileProgress<S>>(line).ok())
        .map(|progress| (progress.path.clone(), progress))
        .collect();
    (progress, size)
}

/// Replace the progress file as a whole. No fsync: a damaged file only costs a
/// full read.
fn save<S: FileState>(file: &ProgressFile, reads: &[FileRead<S>]) -> io::Result<()> {
    let header = serde_json::to_vec(&Header {
        key: file.key.clone(),
    })?;
    let lines: Vec<Vec<u8>> = reads
        .par_iter()
        .filter(|read| read.keep)
        .filter_map(|read| serde_json::to_vec(&read.progress).ok())
        .collect();

    // Whoever holds the lock is writing. Progress is optional, so do not wait.
    // The lock also lets the temporary file have one name, so that one left by
    // a process that died is overwritten by the next save.
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&file.lock)?;
    lock.try_lock_exclusive()?;
    let temp = file.path.with_extension("jsonl.tmp");
    let written = File::create(&temp)
        .and_then(|out| {
            let mut out = BufWriter::new(out);
            for line in std::iter::once(&header).chain(&lines) {
                out.write_all(line)?;
                out.write_all(b"\n")?;
            }
            out.flush()
        })
        .and_then(|()| fs::rename(&temp, &file.path));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::ProgressFile;
    use crate::parsers::{CLIParser, ClaudeCodeParser, CodexParser};
    use crate::types::{Speed, UsageEntry};
    use serde_json::json;
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    /// Start of the warm window in these tests.
    fn since() -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_800_000_000)
    }

    /// An mtime `secs` after the window start; negative is older than the window.
    fn at(secs: i64) -> SystemTime {
        if secs >= 0 {
            since() + Duration::from_secs(secs as u64)
        } else {
            since() - Duration::from_secs(secs.unsigned_abs())
        }
    }

    struct Logs {
        dir: tempfile::TempDir,
        root: PathBuf,
        parser: Box<dyn CLIParser>,
        progress: ProgressFile,
    }

    impl Logs {
        fn new(root: &str, parser: impl Fn(PathBuf) -> Box<dyn CLIParser>) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().join(root);
            std::fs::create_dir_all(&root).unwrap();
            let progress = ProgressFile {
                path: dir.path().join("progress.jsonl"),
                key: "v1".into(),
                lock: dir.path().join("progress.lock"),
            };
            Self {
                parser: parser(root.clone()),
                root,
                progress,
                dir,
            }
        }

        fn claude() -> Self {
            Self::new("projects", |root| {
                Box::new(ClaudeCodeParser::with_data_dir(root))
            })
        }

        fn codex() -> Self {
            Self::new("sessions", |root| {
                Box::new(CodexParser::with_data_dir(root))
            })
        }

        fn write(&self, name: &str, body: impl AsRef<[u8]>, secs: i64) {
            let path = self.root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, body).unwrap();
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(at(secs))
                .unwrap();
        }

        fn append(&self, name: &str, text: &str, secs: i64) {
            let mut body = std::fs::read(self.root.join(name)).unwrap();
            body.extend(text.as_bytes());
            self.write(name, body, secs);
        }

        fn remove(&self, name: &str) {
            std::fs::remove_file(self.root.join(name)).unwrap();
        }

        fn read(&self) -> Vec<UsageEntry> {
            self.parser
                .parse_recent_files_with_progress(since(), &self.progress)
                .unwrap()
        }

        fn full(&self) -> Vec<UsageEntry> {
            self.parser.parse_recent_files(since()).unwrap()
        }

        /// The invariant: reading with progress equals reading without.
        #[track_caller]
        fn check(&self) -> Vec<UsageEntry> {
            let got = self.read();
            assert_eq!(got, self.full());
            got
        }

        fn saved_bytes(&self) -> Vec<u8> {
            std::fs::read(&self.progress.path).unwrap()
        }

        /// How far the progress file says `name` was read.
        fn saved_offset(&self, name: &str) -> u64 {
            self.saved()
                .iter()
                .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
                .find(|line| line["path"].as_str().unwrap().ends_with(name))
                .unwrap()["offset"]
                .as_u64()
                .unwrap()
        }

        fn len(&self, name: &str) -> u64 {
            std::fs::metadata(self.root.join(name)).unwrap().len()
        }

        fn temporary(&self) -> PathBuf {
            self.dir.path().join("progress.jsonl.tmp")
        }

        /// Lines of the progress file, without the header.
        fn saved(&self) -> Vec<String> {
            std::fs::read_to_string(&self.progress.path)
                .unwrap()
                .lines()
                .skip(1)
                .map(String::from)
                .collect()
        }
    }

    // ---- Claude Code lines ----

    fn claude_line(id: u64, output: u64, cwd: Option<&str>) -> String {
        let mut line = json!({
            "timestamp": "2026-12-01T10:00:00Z",
            "requestId": format!("req-{id}"),
            "costUSD": id as f64 * 0.1 + 0.2,
            "message": {"id": format!("msg-{id}"), "model": "claude-sonnet-4",
                        "usage": {"input_tokens": 10, "output_tokens": output}},
        });
        if let Some(cwd) = cwd {
            line["cwd"] = cwd.into();
        }
        line.to_string()
    }

    fn cwd_line(cwd: &str) -> String {
        json!({"type": "user", "cwd": cwd}).to_string()
    }

    /// A line that adds `len` bytes to a log and nothing to its progress.
    fn filler(len: usize) -> String {
        json!({"type": "user", "content": "x".repeat(len)}).to_string() + "\n"
    }

    // ---- Codex lines ----

    fn codex_line(line_type: &str, payload: serde_json::Value) -> String {
        format!(
            r#"{{"timestamp":"2026-12-01T10:00:00.000Z","type":"{line_type}","payload":{payload}}}"#
        )
    }

    fn meta(id: &str, forked_from: Option<&str>) -> String {
        let mut payload = json!({"id": id, "model_provider": "openai", "cwd": "/work"});
        if let Some(parent) = forked_from {
            payload["forked_from_id"] = parent.into();
        }
        codex_line("session_meta", payload)
    }

    fn context(model: &str) -> String {
        codex_line("turn_context", json!({"model": model}))
    }

    fn started() -> String {
        codex_line("event_msg", json!({"type": "task_started"}))
    }

    fn tier(name: &str) -> String {
        codex_line(
            "event_msg",
            json!({"type": "thread_settings_applied",
                   "thread_settings": {"service_tier": name}}),
        )
    }

    fn usage(input: u64) -> serde_json::Value {
        json!({"input_tokens": input, "cached_input_tokens": input / 4,
               "cache_write_input_tokens": input / 8, "output_tokens": input / 10,
               "reasoning_output_tokens": 0, "total_tokens": input + input / 10})
    }

    fn record(input: u64) -> String {
        codex_line("token_usage_record", json!({"usage": usage(input)}))
    }

    fn count(total: u64, last: Option<u64>) -> String {
        let mut info = json!({"total_token_usage": usage(total)});
        if let Some(last) = last {
            info["last_token_usage"] = usage(last);
        }
        codex_line("event_msg", json!({"type": "token_count", "info": info}))
    }

    fn zst(bytes: &[u8]) -> Vec<u8> {
        ruzstd::encoding::compress_to_vec(bytes, ruzstd::encoding::CompressionLevel::Fastest)
    }

    // ---- the invariant over file changes, both CLIs ----

    /// `line(file, n)` is line `n` of the log `file`; different files hold
    /// different sessions.
    fn check_file_changes(logs: Logs, line: impl Fn(u64, u64) -> String) {
        let body = |file: u64, lines: std::ops::Range<u64>| -> String {
            lines.map(|n| line(file, n) + "\n").collect()
        };

        logs.write("a.jsonl", body(1, 0..3), 1);
        let first = logs.check();
        assert!(!first.is_empty());
        assert_eq!(logs.check(), first, "nothing changed");

        logs.append("a.jsonl", &body(1, 3..5), 2);
        assert!(logs.check().len() > first.len(), "lines appended");

        logs.write("b.jsonl", body(2, 0..3), 3);
        logs.check();

        logs.remove("a.jsonl");
        logs.check();

        logs.write("b.jsonl", body(2, 0..2), 4);
        logs.check();

        logs.write("b.jsonl", body(3, 0..6), 5);
        logs.check();

        let before = logs.check().len();
        let next = line(3, 6) + "\n";
        let (head, tail) = next.split_at(next.len() / 2);
        logs.append("b.jsonl", head, 6);
        assert_eq!(logs.check().len(), before);
        logs.append("b.jsonl", tail, 7);
        assert_eq!(logs.check().len(), before + 1);

        logs.append("b.jsonl", &line(3, 7), 8);
        assert_eq!(logs.check().len(), before + 2, "no line ending yet");
        assert_eq!(logs.check().len(), before + 2, "counted once per run");
        logs.append("b.jsonl", &format!("\n{}\n", line(3, 8)), 9);
        assert_eq!(logs.check().len(), before + 3);
    }

    #[test]
    fn test_claude_progress_matches_a_full_read_across_file_changes() {
        check_file_changes(Logs::claude(), |file, n| {
            claude_line(file * 100 + n, 5, Some("/work"))
        });
    }

    #[test]
    fn test_codex_progress_matches_a_full_read_across_file_changes() {
        check_file_changes(Logs::codex(), |file, n| match n {
            0 => meta(&format!("s{file}"), None),
            _ => count(file * 10_000 + n * 100, Some(100)),
        });
    }

    #[test]
    fn test_claude_appended_copy_of_a_response_with_more_tokens_replaces_it() {
        let logs = Logs::claude();
        logs.write("s.jsonl", claude_line(1, 3, Some("/w")) + "\n", 1);
        logs.check();
        logs.append("s.jsonl", &(claude_line(1, 619, Some("/w")) + "\n"), 2);
        let got = logs.check();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].output_tokens, 619);
    }

    // ---- seeded random sequences ----

    struct Rng(u64);

    impl Rng {
        /// A linear congruential generator; the high bits are the random ones.
        fn below(&mut self, n: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) % n
        }
    }

    #[derive(Clone, Default)]
    struct Model {
        content: String,
        /// What completes the last line before anything else is appended.
        pending: String,
    }

    struct Spec<'a> {
        names: &'a [&'a str],
        /// Files whose removal or truncation changes what others mean in a way
        /// progress deliberately does not follow.
        kept: &'a [usize],
        compresses: bool,
        line: fn(&mut Rng, usize) -> String,
        /// First line of a rewrite of a kept file.
        head: fn(&mut Rng) -> String,
    }

    fn random_sequence(logs: Logs, spec: &Spec, seed: u64) {
        let mut rng = Rng(seed);
        let mut files = vec![Model::default(); spec.names.len()];
        for step in 0..60 {
            let i = rng.below(spec.names.len() as u64) as usize;
            let name = spec.names[i];
            let zst_name = format!("{name}.zst");
            let kept = spec.kept.contains(&i);
            let secs = step + 1;
            let lines = |rng: &mut Rng| -> String {
                (0..=rng.below(3))
                    .map(|_| (spec.line)(rng, i) + "\n")
                    .collect()
            };
            let file = &mut files[i];
            let op = rng.below(10);
            match op {
                // Append whole lines.
                0 | 1 => {
                    file.content += &std::mem::take(&mut file.pending);
                    file.content += &lines(&mut rng);
                }
                // Append half a line.
                2 => {
                    file.content += &std::mem::take(&mut file.pending);
                    let line = (spec.line)(&mut rng, i) + "\n";
                    let (head, tail) = line.split_at(1 + rng.below(line.len() as u64 - 2) as usize);
                    file.content += head;
                    file.pending = tail.into();
                }
                // Append a line without its ending.
                3 => {
                    file.content += &std::mem::take(&mut file.pending);
                    file.content += &(spec.line)(&mut rng, i);
                    file.pending = "\n".into();
                }
                // Rewrite with other content, shorter or longer.
                4 => {
                    file.content = String::new();
                    if kept {
                        file.content = (spec.head)(&mut rng) + "\n";
                    }
                    for _ in 0..rng.below(4) {
                        file.content += &lines(&mut rng);
                    }
                    file.pending.clear();
                }
                5 if !kept && !file.content.is_empty() => {
                    let len = rng.below(file.content.len() as u64) as usize;
                    file.content.truncate(len);
                    file.pending.clear();
                }
                // Append enough to be saved, in bytes of its own.
                9 => {
                    file.content += &std::mem::take(&mut file.pending);
                    let content = format!("{seed}-{step};").repeat(1000);
                    file.content +=
                        &(json!({"type": "user", "content": content}).to_string() + "\n");
                }
                _ => {}
            }
            let _ = std::fs::remove_file(logs.root.join(name));
            let _ = std::fs::remove_file(logs.root.join(&zst_name));
            match op {
                6 if !kept => *file = Model::default(),
                // Older than the window.
                7 => logs.write(name, &file.content, secs - 10_000),
                8 if spec.compresses => logs.write(&zst_name, zst(file.content.as_bytes()), secs),
                _ => logs.write(name, &file.content, secs),
            }
            let got = logs.read();
            assert_eq!(got, logs.full(), "seed {seed} step {step} op {op} {name}");
        }
    }

    #[test]
    fn test_claude_progress_matches_a_full_read_over_random_changes() {
        let spec = Spec {
            names: &[
                "p/s0.jsonl",
                "p/s1.jsonl",
                "p/s0/subagents/agent-a.jsonl",
                "p/s1/subagents/agent-b.jsonl",
            ],
            // A deleted parent keeps its launch project on purpose.
            kept: &[0, 1],
            compresses: false,
            line: |rng, _| {
                let cwd = [None, None, Some("/w/x"), Some("/w/y")][rng.below(4) as usize];
                match rng.below(5) {
                    0 => cwd_line(cwd.unwrap_or("/w/z")),
                    1 => r#"{"type":"user","message":{"content":"hi"}}"#.into(),
                    _ => claude_line(rng.below(12), rng.below(50), cwd),
                }
            },
            head: |rng| cwd_line(["/w/x", "/w/y"][rng.below(2) as usize]),
        };
        for seed in 0..20 {
            random_sequence(Logs::claude(), &spec, seed);
        }
    }

    #[test]
    fn test_codex_progress_matches_a_full_read_over_random_changes() {
        let spec = Spec {
            names: &[
                "rollout-s0.jsonl",
                "rollout-s1.jsonl",
                "rollout-s2.jsonl",
                "rollout-s3.jsonl",
            ],
            kept: &[],
            compresses: true,
            line: |rng, i| {
                let id = format!("s{i}");
                let parent = format!("s{}", rng.below(i.max(1) as u64));
                match rng.below(12) {
                    0 => meta(&id, (i > 0).then_some(parent.as_str())),
                    1 => context(["gpt-5.5", "gpt-6-sol"][rng.below(2) as usize]),
                    2 => started(),
                    3 => tier(["default", "priority", "flex"][rng.below(3) as usize]),
                    4 => record(rng.below(5) * 80),
                    5 => count((rng.below(20) + 1) * 100, None),
                    _ => count((rng.below(20) + 1) * 100, Some((rng.below(3) + 1) * 100)),
                }
            },
            head: |_| String::new(),
        };
        for seed in 0..20 {
            random_sequence(Logs::codex(), &spec, seed);
        }
    }

    // ---- state carried over the saved offset ----

    #[test]
    fn test_codex_turn_state_carries_over_the_saved_offset() {
        let logs = Logs::codex();
        let start = [
            meta("s", None),
            context("gpt-5.5"),
            tier("priority"),
            started(),
            context("gpt-6-sol"),
            tier("flex"),
        ];
        logs.write("rollout-s.jsonl", start.join("\n") + "\n", 1);
        assert!(logs.check().is_empty());

        logs.append("rollout-s.jsonl", &(count(100, Some(100)) + "\n"), 2);
        let got = logs.check();
        assert_eq!(got[0].price_modifiers.speed, Speed::Fast);
        assert_eq!(got[0].model.as_deref(), Some("gpt-6-sol"));
        assert_eq!(got[0].provider.as_deref(), Some("openai"));
        assert_eq!(got[0].project.as_deref(), Some("/work"));

        let next = [started(), count(200, Some(100))];
        logs.append("rollout-s.jsonl", &(next.join("\n") + "\n"), 3);
        assert_eq!(logs.check()[1].price_modifiers.speed, Speed::Flex);
    }

    #[test]
    fn test_codex_usage_record_split_from_its_token_count() {
        let logs = Logs::codex();
        let start = [meta("s", None), record(800)];
        logs.write("rollout-s.jsonl", start.join("\n") + "\n", 1);
        assert!(logs.check().is_empty());

        logs.append("rollout-s.jsonl", &(count(100, Some(100)) + "\n"), 2);
        let got = logs.check();
        assert_eq!(got[0].output_tokens, 80);
    }

    #[test]
    fn test_codex_reemission_split_from_the_original() {
        let logs = Logs::codex();
        let start = [meta("s", None), count(100, Some(100))];
        logs.write("rollout-s.jsonl", start.join("\n") + "\n", 1);
        assert_eq!(logs.check().len(), 1);

        // The record belongs to the next request, not to the repeat after it.
        let next = [record(800), count(100, Some(100)), count(200, Some(100))];
        logs.append("rollout-s.jsonl", &(next.join("\n") + "\n"), 2);
        assert_eq!(logs.check()[1].output_tokens, 80);
    }

    fn check_older_parent(name: &str, pack: fn(&[u8]) -> Vec<u8>) {
        let logs = Logs::codex();
        let parent = [meta("P", None), count(100, Some(100))].join("\n") + "\n";
        logs.write(name, pack(parent.as_bytes()), -100);
        let fork = [
            meta("F", Some("P")),
            count(100, Some(100)),
            count(300, Some(200)),
        ];
        logs.write("rollout-F.jsonl", fork.join("\n") + "\n", 1);

        assert_eq!(logs.check().len(), 2, "the replay collapses");
        assert_eq!(logs.saved().len(), 2, "the ancestor is kept too");
        assert_eq!(logs.check().len(), 2);
        logs.append("rollout-F.jsonl", &(count(600, Some(300)) + "\n"), 2);
        assert_eq!(logs.check().len(), 3);
    }

    #[test]
    fn test_codex_fork_of_a_parent_older_than_the_window() {
        check_older_parent("rollout-P.jsonl", <[u8]>::to_vec);
    }

    #[test]
    fn test_codex_fork_of_a_compressed_ancestor() {
        check_older_parent("rollout-P.jsonl.zst", zst);
    }

    #[test]
    fn test_claude_subagent_read_before_its_parent_has_a_cwd() {
        let logs = Logs::claude();
        let agent = "p/s/subagents/agent-a.jsonl";
        let lines = [
            claude_line(1, 5, None),
            cwd_line("/w/demo"),
            claude_line(2, 5, Some("/w/demo/sub")),
        ];
        logs.write(agent, lines.join("\n") + "\n", 1);
        logs.write("p/s.jsonl", "{\"type\":\"mode\"}\n", 1);
        let projects = |got: Vec<UsageEntry>| -> Vec<Option<String>> {
            got.into_iter().map(|e| e.project).collect()
        };
        let demo = Some("/w/demo".to_string());
        assert_eq!(projects(logs.check()), [None, demo.clone()]);

        // The same project as the subagent's own, which its first entry lacks.
        logs.append("p/s.jsonl", &(cwd_line("/w/demo") + "\n"), 2);
        assert_eq!(projects(logs.check()), [demo.clone(), demo.clone()]);

        logs.write("p/s.jsonl", cwd_line("/w/other") + "\n", 3);
        let other = Some("/w/other".to_string());
        assert_eq!(projects(logs.check()), [other.clone(), other.clone()]);

        // A deleted parent keeps what was learned from it, once that is saved.
        logs.append(agent, &filler(8000), 4);
        logs.check();
        logs.remove("p/s.jsonl");
        assert_eq!(projects(logs.read()), [other.clone(), other]);
    }

    // ---- only what was added is read ----

    #[test]
    fn test_unchanged_files_are_not_opened() {
        for (logs, line) in [
            (
                Logs::claude(),
                (|n| claude_line(1, n, Some("/w"))) as fn(u64) -> String,
            ),
            (Logs::codex(), |n| count(100, Some(n))),
        ] {
            logs.write("s.jsonl", line(11) + "\n", 1);
            let first = logs.check();
            logs.write("s.jsonl", line(22) + "\n", 1);
            assert_ne!(logs.full(), first);
            assert_eq!(logs.read(), first);
        }
    }

    #[test]
    fn test_appended_files_are_read_from_the_saved_offset() {
        let logs = Logs::claude();
        let body: String = (0..60).map(|n| claude_line(n, 11, None) + "\n").collect();
        assert!(body.len() > 8192);
        logs.write("s.jsonl", &body, 1);
        logs.check();

        // A change far before the saved offset goes unnoticed.
        let body = body.replacen(r#""output_tokens":11"#, r#""output_tokens":22"#, 1);
        logs.write("s.jsonl", body + &claude_line(60, 11, None) + "\n", 2);
        let got = logs.read();
        assert_eq!(got.len(), 61);
        assert_eq!(got[0].output_tokens, 11);
    }

    // ---- the progress file ----

    /// Two logs whose content then changes without their length or mtime.
    fn replaced_behind_progress() -> Logs {
        let logs = Logs::claude();
        logs.write("a.jsonl", claude_line(1, 11, None) + "\n", 1);
        logs.write("b.jsonl", claude_line(2, 11, None) + "\n", 1);
        logs.check();
        logs.write("a.jsonl", claude_line(1, 22, None) + "\n", 1);
        logs.write("b.jsonl", claude_line(2, 22, None) + "\n", 1);
        logs
    }

    #[test]
    fn test_progress_saved_under_another_key_is_ignored() {
        let mut logs = replaced_behind_progress();
        logs.progress.key = "v2".into();
        logs.check();
        assert!(logs.saved_bytes().starts_with(b"{\"key\":\"v2\"}\n"));
    }

    #[test]
    fn test_damaged_progress_header_is_ignored() {
        let logs = replaced_behind_progress();
        let saved = std::fs::read_to_string(&logs.progress.path).unwrap();
        let (_, lines) = saved.split_once('\n').unwrap();
        std::fs::write(&logs.progress.path, format!("{{\"key\n{lines}")).unwrap();
        logs.check();
        assert!(logs.saved_bytes().starts_with(b"{\"key\":\"v1\"}\n"));
    }

    #[test]
    fn test_damaged_progress_line_loses_only_that_file() {
        let logs = replaced_behind_progress();
        let saved = std::fs::read_to_string(&logs.progress.path).unwrap();
        let damaged: Vec<&str> = saved
            .lines()
            .map(|line| {
                if line.contains("a.jsonl") {
                    &line[..line.len() / 2]
                } else {
                    line
                }
            })
            .collect();
        std::fs::write(&logs.progress.path, damaged.join("\n")).unwrap();

        let outputs: Vec<u64> = logs.read().iter().map(|e| e.output_tokens).collect();
        assert_eq!(outputs, [22, 11]);
    }

    #[test]
    fn test_progress_in_a_missing_directory_still_reads_everything() {
        let mut logs = Logs::claude();
        logs.progress.path = logs.dir.path().join("missing").join("progress.jsonl");
        logs.write("s.jsonl", claude_line(1, 11, None) + "\n", 1);
        assert_eq!(logs.check().len(), 1);
        assert_eq!(logs.check().len(), 1);
    }

    #[test]
    fn test_progress_is_saved_only_when_enough_was_read() {
        let logs = Logs::claude();
        let a = claude_line(1, 11, None) + "\n";
        logs.write("a.jsonl", &a, 1);
        logs.write("b.jsonl", claude_line(2, 11, None), 1);
        logs.check();
        let saved = logs.saved_bytes();

        logs.check();
        assert_eq!(logs.saved_bytes(), saved, "nothing read");
        logs.write("a.jsonl", &a, 2);
        logs.check();
        assert_eq!(logs.saved_bytes(), saved, "only the mtime changed");
        logs.remove("b.jsonl");
        logs.check();
        assert_eq!(logs.saved_bytes(), saved, "only a file left");
        logs.append("a.jsonl", &(claude_line(3, 11, None) + "\n"), 3);
        logs.check();
        assert_eq!(logs.saved_bytes(), saved, "less than the progress file");

        logs.append("a.jsonl", &filler(saved.len()), 4);
        assert_eq!(logs.check().len(), 2);
        assert_eq!(logs.saved().len(), 1, "the removed file is dropped");
        assert_eq!(logs.saved_offset("a.jsonl"), logs.len("a.jsonl"));
    }

    #[test]
    fn test_progress_left_mostly_unused_is_dropped() {
        let logs = Logs::claude();
        for (id, name) in ["a.jsonl", "b.jsonl", "c.jsonl"].iter().enumerate() {
            logs.write(name, claude_line(id as u64, 11, None) + "\n", 1);
        }
        logs.check();

        // The window moves on: two of the three logs are now older than it.
        logs.write("b.jsonl", claude_line(1, 11, None) + "\n", -1);
        logs.write("c.jsonl", claude_line(2, 11, None) + "\n", -1);
        assert_eq!(logs.check().len(), 1);
        assert_eq!(logs.saved().len(), 1);
        assert_eq!(logs.saved_offset("a.jsonl"), logs.len("a.jsonl"));
    }

    #[test]
    fn test_a_file_read_again_from_the_start_counts_whole_toward_saving() {
        let logs = Logs::claude();
        logs.write(
            "a.jsonl",
            claude_line(1, 11, None) + "\n" + &filler(8000),
            1,
        );
        logs.check();
        logs.write(
            "a.jsonl",
            claude_line(2, 11, None) + "\n" + &filler(8000),
            2,
        );
        logs.check();
        assert!(logs.saved()[0].contains("msg-2"));
    }

    /// Appends one line at a time, each too little to be saved.
    fn check_skipped_saves(logs: Logs, start: &[String], appends: &[String]) {
        logs.write("s.jsonl", start.join("\n") + "\n", 1);
        logs.check();
        let saved = logs.saved_bytes();
        for (i, line) in appends.iter().enumerate() {
            logs.append("s.jsonl", &(line.clone() + "\n"), 2 + i as i64);
            logs.check();
            assert_eq!(logs.saved_bytes(), saved, "append {i}");
        }
    }

    #[test]
    fn test_claude_resumes_repeatedly_from_progress_that_was_not_saved_again() {
        let start: Vec<String> = (0..12).map(|n| claude_line(n, 5, None)).collect();
        check_skipped_saves(
            Logs::claude(),
            &start,
            &[
                cwd_line("/w/demo"),
                claude_line(20, 5, None),
                claude_line(3, 90, None),
                claude_line(20, 70, None),
            ],
        );
    }

    #[test]
    fn test_codex_resumes_repeatedly_from_progress_that_was_not_saved_again() {
        let mut start = vec![meta("s", None), context("gpt-5.5"), started()];
        start.extend((1..12).map(|n| count(n * 100, Some(100))));
        check_skipped_saves(
            Logs::codex(),
            &start,
            &[
                tier("priority"),
                count(1200, Some(100)),
                started(),
                context("gpt-6-sol"),
                record(800),
                count(1300, Some(100)),
                count(1300, Some(100)),
            ],
        );
    }

    #[test]
    fn test_resuming_twice_reads_from_the_newly_saved_offset() {
        let logs = Logs::claude();
        logs.write(
            "s.jsonl",
            claude_line(1, 11, None) + "\n" + &filler(6000),
            1,
        );
        logs.check();
        // Ending in other bytes than the first save did, so its hash differs.
        logs.append(
            "s.jsonl",
            &(filler(20_000) + &claude_line(2, 11, None) + "\n"),
            2,
        );
        logs.check();
        assert_eq!(logs.saved_offset("s.jsonl"), logs.len("s.jsonl"));

        // A change far before the saved offset goes unnoticed.
        let body = std::fs::read_to_string(logs.root.join("s.jsonl")).unwrap();
        let body = body.replacen(r#""output_tokens":11"#, r#""output_tokens":22"#, 1);
        logs.write("s.jsonl", body + &claude_line(3, 11, None) + "\n", 3);
        let got = logs.read();
        assert_eq!(got.len(), 3);
        assert_eq!(got[0].output_tokens, 11);
    }

    #[test]
    fn test_a_rewrite_of_the_same_length_is_noticed_by_its_mtime() {
        let logs = Logs::claude();
        logs.write("s.jsonl", claude_line(1, 11, None) + "\n", 1);
        logs.check();
        logs.write("s.jsonl", claude_line(1, 22, None) + "\n", 2);
        assert_eq!(logs.check()[0].output_tokens, 22);
    }

    #[test]
    fn test_unchanged_compressed_rollout_is_not_opened() {
        let logs = Logs::codex();
        let name = "rollout-s.jsonl.zst";
        let rollout = [meta("s", None), count(100, Some(100))].join("\n");
        logs.write(name, zst(rollout.as_bytes()), 1);
        let first = logs.check();
        assert_eq!(first.len(), 1);

        logs.write(name, vec![0; logs.len(name) as usize], 1);
        assert_eq!(logs.read(), first);
    }

    #[test]
    fn test_temporary_file_left_by_a_dead_process_is_overwritten() {
        let logs = Logs::claude();
        std::fs::write(logs.temporary(), "half a progress file").unwrap();
        logs.write("s.jsonl", claude_line(1, 11, None) + "\n", 1);
        logs.check();
        assert!(!logs.temporary().exists());
        assert_eq!(logs.saved().len(), 1);
    }

    #[test]
    fn test_progress_is_not_saved_while_the_lock_is_held() {
        let logs = Logs::claude();
        let lock = std::fs::File::create(&logs.progress.lock).unwrap();
        fs2::FileExt::lock_exclusive(&lock).unwrap();
        logs.write("s.jsonl", claude_line(1, 11, None) + "\n", 1);
        assert_eq!(logs.check().len(), 1);
        assert!(!logs.progress.path.exists());
        assert!(!logs.temporary().exists());

        drop(lock);
        logs.check();
        assert_eq!(logs.saved().len(), 1);
    }

    #[test]
    fn test_progress_that_cannot_be_renamed_into_place_leaves_no_temporary_file() {
        let logs = Logs::claude();
        std::fs::create_dir(&logs.progress.path).unwrap();
        logs.write("s.jsonl", claude_line(1, 11, None) + "\n", 1);
        assert_eq!(logs.check().len(), 1);
        assert!(!logs.temporary().exists());
    }

    #[test]
    fn test_a_file_that_cannot_be_read_does_not_stop_the_others() {
        let logs = Logs::claude();
        logs.write("a.jsonl", claude_line(1, 11, None) + "\n", 1);
        logs.write("b.jsonl", claude_line(2, 11, None) + "\n", 1);
        logs.check();
        let read_all = || {
            logs.parser
                .parse_recent_files_with_progress(UNIX_EPOCH, &logs.progress)
                .unwrap()
        };

        logs.remove("a.jsonl");
        std::fs::create_dir(logs.root.join("a.jsonl")).unwrap();
        assert_eq!(read_all().len(), 1);
        logs.append("b.jsonl", &filler(8000), 2);
        assert_eq!(read_all().len(), 1);
        assert_eq!(logs.saved().len(), 1, "it loses its progress");
    }
}

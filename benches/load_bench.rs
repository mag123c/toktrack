//! End-to-end load time with a warm cache: what a user waits for on every start.
//!
//! Compare two revisions with a saved baseline:
//!
//! ```bash
//! cargo bench --bench load_bench -- --save-baseline before
//! cargo bench --bench load_bench -- --baseline before
//! ```
//!
//! The logs are generated in the proportions of real ones (most bytes are tool
//! output, few lines carry usage), so results compare across machines. All of
//! them count as changed since yesterday, which makes this a heavy user's day.
//! Set `TOKTRACK_BENCH_REAL=1` to read this machine's Claude Code and Codex logs
//! instead. The toktrack cache lives in a temporary home either way.

use chrono::Utc;
use criterion::{criterion_group, criterion_main, BatchSize, Criterion};
use std::fs::{self, File, OpenOptions};
use std::hint::black_box;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use toktrack::services::pricing::PRICING_CACHE_VERSION;
use toktrack::services::DataLoaderService;

const MIB: usize = 1024 * 1024;
/// One long session among many ordinary ones, as in real log folders.
const SESSION_SIZES: [usize; 25] = {
    let mut sizes = [8 * MIB; 25];
    sizes[0] = 128 * MIB;
    sizes
};

/// Variables that would let another parser find real logs outside the temporary
/// home.
const OTHER_LOG_VARIABLES: [&str; 13] = [
    "ANTIGRAVITY_GEMINI_DIRS",
    "CLINE_DATA_DIR",
    "CLINE_DIR",
    "CLINE_SESSION_DATA_DIR",
    "COPILOT_HOME",
    "GEMINI_CLI_HOME",
    "GROK_HOME",
    "OPENCODE_DATA_DIR",
    "PI_AGENT_DIR",
    "PI_CODING_AGENT_SESSION_DIR",
    "PI_CONFIG_DIR",
    "QWEN_HOME",
    "XDG_DATA_HOME",
];

#[derive(Clone, Copy)]
enum Cli {
    Claude,
    Codex,
}

impl Cli {
    fn name(self) -> &'static str {
        match self {
            Cli::Claude => "claude",
            Cli::Codex => "codex",
        }
    }

    fn root_env(self) -> &'static str {
        match self {
            Cli::Claude => "CLAUDE_CONFIG_DIR",
            Cli::Codex => "CODEX_HOME",
        }
    }

    fn session_path(self, root: &Path, index: usize) -> PathBuf {
        match self {
            Cli::Claude => root.join(format!("projects/-work-demo/session-{index}.jsonl")),
            Cli::Codex => root.join(format!("sessions/rollout-session-{index}.jsonl")),
        }
    }

    fn header(self, session: usize) -> String {
        match self {
            Cli::Claude => String::new(),
            Cli::Codex => {
                let ts = Utc::now().to_rfc3339();
                format!(
                    concat!(
                        r#"{{"timestamp":"{ts}","ordinal":0,"type":"session_meta","payload":{{"id":"session-{s}","model_provider":"openai","cwd":"/work/demo"}}}}"#,
                        "\n",
                        r#"{{"timestamp":"{ts}","ordinal":1,"type":"turn_context","payload":{{"model":"gpt-5.5","cwd":"/work/demo"}}}}"#,
                        "\n"
                    ),
                    ts = ts,
                    s = session
                )
            }
        }
    }

    /// Five lines of tool output followed by one line with usage.
    fn turn(self, session: usize, turn: usize) -> String {
        let ts = Utc::now().to_rfc3339();
        let code = r#"    let value = map.get(\"usage\").unwrap_or(&default); // 0123456789\n"#;
        let output = code.repeat(24 * 1024 / code.len());
        let mut lines = String::new();
        for _ in 0..5 {
            lines += &match self {
                Cli::Claude => format!(
                    r#"{{"parentUuid":"p","cwd":"/work/demo","type":"user","message":{{"role":"user","content":[{{"type":"tool_result","content":"{output}"}}]}},"timestamp":"{ts}"}}"#
                ),
                Cli::Codex => format!(
                    r#"{{"timestamp":"{ts}","ordinal":9,"type":"response_item","payload":{{"type":"custom_tool_call_output","output":"{output}"}}}}"#
                ),
            };
            lines.push('\n');
        }
        lines += &match self {
            Cli::Claude => format!(
                r#"{{"parentUuid":"p","cwd":"/work/demo","type":"assistant","requestId":"req-{session}-{turn}","message":{{"id":"msg-{session}-{turn}","model":"claude-opus-4-1-20250805","content":[{{"type":"text","text":"{text}"}}],"usage":{{"input_tokens":6,"output_tokens":1075,"cache_creation_input_tokens":19693,"cache_read_input_tokens":17079}}}},"timestamp":"{ts}"}}"#,
                text = code.repeat(3 * 1024 / code.len())
            ),
            Cli::Codex => {
                let total = (turn + 1) * 1000;
                format!(
                    r#"{{"timestamp":"{ts}","ordinal":9,"type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{total},"cached_input_tokens":0,"output_tokens":{total},"total_tokens":{total}}},"last_token_usage":{{"input_tokens":1000,"cached_input_tokens":0,"output_tokens":1000,"total_tokens":2000}}}}}}}}"#
                )
            }
        };
        lines.push('\n');
        lines
    }

    fn write_logs(self, root: &Path) {
        for (session, size) in SESSION_SIZES.into_iter().enumerate() {
            let path = self.session_path(root, session);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut file = BufWriter::new(File::create(path).unwrap());
            file.write_all(self.header(session).as_bytes()).unwrap();
            let mut written = 0;
            for turn in 0.. {
                let lines = self.turn(session, turn);
                file.write_all(lines.as_bytes()).unwrap();
                written += lines.len();
                if written >= size {
                    break;
                }
            }
            file.flush().unwrap();
        }
    }
}

/// Point toktrack at `home` with an empty price table that counts as fresh, so
/// neither the user's cache nor the network takes part.
fn use_home(home: &Path) {
    let toktrack = home.join(".toktrack");
    fs::create_dir_all(&toktrack).unwrap();
    let prices = format!(
        r#"{{"version":{PRICING_CACHE_VERSION},"fetched_at":{},"models":{{}}}}"#,
        Utc::now().timestamp()
    );
    fs::write(toktrack.join("pricing.json"), prices).unwrap();
    std::env::set_var("HOME", home);
}

fn load() {
    let result = black_box(DataLoaderService::new().load().unwrap());
    assert!(result.summaries.iter().any(|day| day.total_tokens() > 0));
}

fn bench_warm_load(c: &mut Criterion) {
    // The home directory cannot be redirected on Windows, where this would
    // write to the user's own cache.
    if !cfg!(unix) {
        eprintln!("Skipping warm_load: needs a redirectable home directory");
        return;
    }
    let real_home = PathBuf::from(std::env::var_os("HOME").unwrap());
    let real_root = |cli: Cli| {
        std::env::var_os(cli.root_env())
            .map_or_else(|| real_home.join(format!(".{}", cli.name())), PathBuf::from)
    };
    let real_logs = std::env::var_os("TOKTRACK_BENCH_REAL")
        .map(|_| [Cli::Claude, Cli::Codex].map(|cli| (cli, real_root(cli))));

    for variable in OTHER_LOG_VARIABLES {
        std::env::remove_var(variable);
    }

    let mut group = c.benchmark_group("warm_load");
    group.sample_size(10);
    let empty = tempfile::tempdir().unwrap();

    if let Some(logs) = real_logs {
        for (cli, root) in logs {
            let home = tempfile::tempdir().unwrap();
            use_home(home.path());
            for other in [Cli::Claude, Cli::Codex] {
                std::env::set_var(other.root_env(), empty.path());
            }
            std::env::set_var(cli.root_env(), root);
            let mut primed = false;
            group.bench_function(format!("{}/real", cli.name()), |b| {
                if !std::mem::replace(&mut primed, true) {
                    load();
                    load();
                }
                b.iter(load)
            });
        }
        return;
    }

    for cli in [Cli::Claude, Cli::Codex] {
        let home = tempfile::tempdir().unwrap();
        use_home(home.path());
        let logs = tempfile::tempdir().unwrap();
        cli.write_logs(logs.path());
        for other in [Cli::Claude, Cli::Codex] {
            std::env::set_var(other.root_env(), empty.path());
        }
        std::env::set_var(cli.root_env(), logs.path());
        load(); // builds the daily cache
        load(); // first warm run

        group.bench_function(format!("{}/unchanged", cli.name()), |b| b.iter(load));

        let session = cli.session_path(logs.path(), 0);
        let mut turn = 1_000_000;
        group.bench_function(format!("{}/one_turn_added", cli.name()), |b| {
            b.iter_batched(
                || {
                    turn += 1;
                    let mut file = OpenOptions::new().append(true).open(&session).unwrap();
                    file.write_all(cli.turn(0, turn).as_bytes()).unwrap();
                },
                |()| load(),
                BatchSize::PerIteration,
            )
        });
    }
    group.finish();
}

criterion_group!(benches, bench_warm_load);
criterion_main!(benches);

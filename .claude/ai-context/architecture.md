# Architecture

## Layers
```
TUI[ratatui] → CLI[clap] → Services → Parsers[trait] → Cache
```

## Paths
- `src/tui/` - TUI (app.rs, theme.rs, widgets/)
- `src/cli/` - CLI commands
- `src/services/` - aggregator, pricing, cache, update_checker, normalizer, data_loader, config, project_roots, worktrees
- `src/parsers/` - CLIParser trait + impls
- `src/types/` - UsageEntry, errors

## TUI Widgets
| Widget | Purpose |
|--------|---------|
| `theme.rs` | Theme enum (Dark/Light), auto-detect via `terminal-light`, 10 semantic color methods + heatmap_color |
| `app.rs` | ViewMode (Dashboard{tab}/SourceDetail), TuiConfig (initial_view_mode, initial_tab), event loop, Theme::detect() before raw mode |
| `widgets/spinner.rs` | Loading animation (dots/braille) |
| `widgets/heatmap.rs` | 52-week heatmap (2x2 blocks, 14 rows, responsive, colorblind-accessible) |
| `widgets/tabs.rs` | Tab enum (Overview/Stats/Models), TabBar widget, next/prev/from_number |
| `widgets/stats.rs` | Stats view (6 cards: tokens, avg, peak, cost, avg cost, active days) with TabBar |
| `widgets/overview.rs` | Overview tab (hero stat, cost, heatmap, source bars, TabBar, keybindings) |
| `widgets/source_detail.rs` | Source drill-down (per-source daily table + models + stats, d/w/m modes) |
| `widgets/models.rs` | Models tab (per-model breakdown, cost %, percentage bar, TabBar, up to 10 models) |
| `widgets/daily.rs` | Daily view (daily/weekly/monthly modes, sparklines, scroll, responsive columns) |
| `widgets/help.rs` | Help popup (keyboard shortcuts overlay, `?` toggle) |
| `widgets/quit_confirm.rs` | Quit confirm popup (Ctrl+C trigger, y/n/Enter/Esc response) |
| `widgets/model_breakdown.rs` | Model breakdown popup (Enter on Daily row, shows per-model cost) |
| `widgets/legend.rs` | Heatmap intensity legend |
| `widgets/projects.rs` | Projects tab (per-project list, `*`-marked root rows, `*` toggles root; folding via `services/project_roots.rs`, display-only — AppData keeps raw per-project maps, loader thread folds with current roots, persisted as `project_roots` in config.toml; `d/w/m/a` scope the list to Today/This week/This month/All time via `ProjectPeriod` — Sunday-start weeks like `Aggregator::weekly`, lists built in `apply_project_roots` into `period_projects_data`, read via `AppData::projects_for`; git worktree keys fold via their main repo — `services/worktrees.rs` reads `<key>/.git` on the loader thread (only once a root is starred) into `AppData.project_links`, links saved to `~/.toktrack/cache/worktree_links.json` and re-checked while the folder exists; unknown `.t3/worktrees/<name>` keys fall back to the one root named `<name>` unless a same-named project lies outside it — the only tool-specific name rule; other tools' worktrees fold through their `.git` link) |

## Core Trait
```rust
trait CLIParser: Send + Sync {
    fn name(&self) -> &str;
    fn data_dir(&self) -> &Path;
    fn file_pattern(&self) -> &str;
    fn parse_file(&self, path: &Path) -> Result<Vec<UsageEntry>>;
    fn parse_all(&self) -> Result<Vec<UsageEntry>>;           // full parse (rayon)
    fn parse_recent_files(&self, since: SystemTime) -> Result<Vec<UsageEntry>>; // mtime filter
    fn parse_recent_files_with_progress(&self, since, progress: &ProgressFile)  // same result, reads only
        -> Result<Vec<UsageEntry>>;  // added bytes (Claude Code, Codex; others default to parse_recent_files)
    fn collect_files(&self) -> Vec<PathBuf>;                  // glob collect
    fn parse_and_dedup(&self, files: &[PathBuf]) -> Result<Vec<UsageEntry>>;    // shared logic
}
```

## Implementations
| Parser | Format | Data Dir | Status |
|--------|--------|----------|--------|
| ClaudeCodeParser | JSONL | ~/.claude/projects/ | ✅ |
| CodexParser | JSONL | ~/.codex/{sessions,archived_sessions}/ | ✅ |
| GeminiParser | JSON + JSONL | ~/.gemini/tmp/*/chats/ (+ ~/.cache/.gemini/tmp/*/chats/) | ✅ (second root holds macOS Seatbelt sandbox sessions) |
| QwenParser | JSONL | ~/.qwen/projects/*/{chats,chats/archive,subagents/*}/ | ✅ (subagent lines name no model → `agent-<id>.meta.json`; dedup by line `uuid`, model and token counts so forked copies count once) |
| GeminiParser (qwen) | JSON + JSONL | ~/.qwen/tmp/*/chats/ | ✅ Qwen Code ≤ 0.17 (Gemini fork, source="qwen"), read through QwenParser |
| OpenCodeParser | SQLite (v1 `message` + v2 `session_message`) + JSON fallback | ~/.local/share/opencode/{opencode.db, storage/message/} | ✅ (v2 rows read first and deduplicated against migrated v1 rows by (message, session); v2 counts `assistant` and `compaction` rows; rows are parsed as they stream, since v2 `data` embeds the full response) |
| PiAgentParser | JSONL | ~/.pi/agent/sessions/ | ✅ |
| AntigravityParser | SQLite + protobuf blobs | ~/.gemini/antigravity*/conversations/*.db (+ `ANTIGRAVITY_GEMINI_DIRS`) | ✅ (gen_metadata → ChatModelMetadata/ModelUsageStats; ts = chat_start.created_at, else steps[last_step_index+1].created_at; recent = max(db, db-wal) mtime) |
| GrokParser | JSONL | ~/.grok/sessions/*/*/updates.jsonl | ✅ (`_x.ai/session/update` + `sessionUpdate == turn_completed` → `usage.modelUsage`; cost from `costUsdTicks`, the only parser deriving it from an integer tick count; absent ticks stay `None` so the turn is not reported as an exact $0) |
| ClineParser | JSON (per session) | ~/.cline/data/sessions/*/*.messages.json | ✅ (assistant `metrics` per message; `inputTokens` nests cache read+write → subtracted for v2 input; `modelInfo.id` provider prefix stripped; project/model/ts fallback from sibling `<id>.json`; `metrics.cost` verbatim, absent → `None`; messages before `metadata.fork.forkedAt` / `metadata.importedFrom.importedAt` skipped; `<root>/<agent>.messages.json` subagent files use the root's `<root>.json`; known gap: compaction `metadata.usageBefore` is not counted — no per-day split and no per-session memory in the daily cache, so counting it could double count permanently) |
| OmpParser | JSONL | ~/.omp/agent/sessions/ (+ `profiles/*/agent/sessions/`, `$XDG_DATA_HOME/omp/`) | ✅ (assistant `message` + `model_usage` lines, i.e. calls outside the conversation; subagent and advisor files nest below their session; forks copy history with entry ids kept, so `request_id` stays `None` to let copies dedupe, and the copy with the highest cost wins because `/tan` zeroes the copied costs; `claude-`/`agy-` entry ids are imports already counted from the original logs → skipped; `reasoningTokens` is part of `output` → subtracted for v2 output; `task` tool results roll up subagent usage and are not read; walks by hand to stay out of `local/`, `node_modules/` and `.omp-gc-compress-*`) |

## Data Flow
```
[Warm Path] cache exists:
1. PricingService::from_cache_only()    → no network
2. parse_recent_files_with_progress(yesterday 00:00)
                                         → mtime filter; Claude Code and Codex read only added bytes
3. cache.load_or_compute(entries)       → cached past + fresh today
4. Aggregator::total_from_daily()       → no raw entries needed
5. Aggregator::by_model_from_daily()    → no raw entries needed

[Cold Path] first run / no cache:
1. parse_all() per parser               → full glob + rayon
2. PricingService::new()                → network fallback
3. cache.load_or_compute(entries)       → build cache
4. Aggregator from summaries

[Aggregation]
- normalize_model_name()       → date suffix removal, dot→hyphen
- display_name()               → TUI friendly: "claude-opus-4-5"→"Opus 4.5"
- Aggregator::merge_by_date()  → combine multi-source summaries
- Aggregator::by_source()      → SourceUsage per CLI
- is_copilot_provider()        → github-copilot cost=0
```

## Parser Optimizations
| Technique | Description | Throughput |
|-----------|-------------|------------|
| Zero-copy serde | `&'a str` borrowed, no String alloc | ~1.0 GiB/s |
| In-place buffer | `&mut [u8]` to simd-json | |
| SIMD parsing | simd-json AVX2/NEON | |
| Line filter | Claude: only lines with a `"usage"` key are parsed; Codex: line and event type are read from the front of the line (`may_matter`), any other layout is parsed in full | |
| rayon parallel | `parse_all()` file-level parallel | ~3.0 GiB/s |

## Cache (~/.toktrack/)
```
cache/
├── {cli}_daily.json        # DailySummary cache (recomputes dates with new entries; days past `CLIParser::log_retention_days` never shrink)
├── {cli}_progress.jsonl    # Claude Code, Codex: how far each warm-window log was read and what was found
└── pricing.json            # LiteLLM 1h TTL
```

Progress (`parsers/progress.rs`): a header line with the key (release version + `CACHE_VERSION`, so both reread the logs once), then one line per file: `offset`, `modified`, a hash of the up to 4 KiB before `offset` (taken from the bytes parsed), and the parser state. A file with the same length and mtime is not opened; a longer one whose hash still matches is read from `offset`; anything else, and any changed `.jsonl.zst`, is read whole. A last line without a line ending counts but is not stored. Saved progress stays valid while logs grow, so it is rewritten only when a run read at least as many new bytes as the loaded file holds (0 if it was unusable); a file read whole counts its length, or when more of its files have left the window than were read. A save keeps only the files of that run, so files that have left since stay until then. Writing takes the daily cache lock without waiting (held: skip) and goes through `{cli}_progress.jsonl.tmp`. It can be deleted at any time; a damaged or unwritable file only costs a full read.

## Deps
```toml
simd-json, ratatui, crossterm, clap, rayon, chrono, directories, serde, reqwest, tokio, fs2, terminal-light
dev: criterion, tempfile
```

## Pre-commit
```bash
make check  # fmt + clippy + test
```

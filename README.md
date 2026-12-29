<p align="center">
  <img src="assets/logo.svg" width="200" alt="toktrack logo">
</p>

<p align="center">
  <a href="https://github.com/mag123c/toktrack/actions/workflows/ci.yml"><img src="https://github.com/mag123c/toktrack/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://www.npmjs.com/package/toktrack"><img src="https://img.shields.io/npm/v/toktrack" alt="npm"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-yellow.svg" alt="License: MIT"></a>
</p>

**English** | [한국어](README.ko.md)

> **⚠️ Did you know?** Claude Code **deletes your session data after 30 days** by default. Once deleted, your token usage and cost history are gone forever — unless you preserve them.

**The token & cost tracker that never loses your history.** Most tools re-read your CLI's session files on every run — so when Claude Code deletes them after 30 days, your cost history goes with them. toktrack keeps a **persistent cache**, so your history survives.

Track usage across **all your AI coding CLIs** — Claude Code, GitHub Copilot CLI, Codex CLI, Gemini CLI, Qwen Code, OpenCode, PI Agent, Antigravity, Grok CLI, Cline, and omp — in one dashboard. Built in Rust, so it stays fast even on huge histories (simd-json + rayon).

![toktrack overview](assets/demo.gif)

## Your year in AI coding

<p align="center">
  <a href="https://github.com/user-attachments/assets/19fb3540-29fc-4cfa-bd5c-dd10eb80c020">
    <picture>
      <source media="(max-width: 600px)" srcset="assets/recap-mobile.gif">
      <img src="assets/recap-preview.gif" alt="Watch a toktrack recap showing 178.69B tokens including cache, Claude Code in first place and 342 active days">
    </picture>
  </a>
</p>

**Make your own 15-second video** from your local AI coding history. Nothing is uploaded.

```bash
npx toktrack@latest recap
```

The video includes an estimated API cost, which may differ from your bill. Add `--hide-cost` to leave it out of both the video and the draft post.

<details>
<summary>Full recap (15 seconds, with sound)</summary>

[Watch the full 15-second video with sound](https://github.com/user-attachments/assets/19fb3540-29fc-4cfa-bd5c-dd10eb80c020)

</details>

<details>
<summary>Export options, keyboard shortcuts and privacy</summary>

toktrack saves a vertical video as `toktrack-<year>-recap.mp4` in the current directory. It preserves existing files. After export, use `[c]` to copy the draft post, `[f]` to show the file, `[p]` to preview the video or `[q]` to quit. Nothing is posted automatically.

- **Choose a year and filename** with `npx toktrack@latest recap --year 2025 -o my-2025.mp4`.
- **Skip the menu** with `--no-share`. CI and redirected input or output skip it automatically.
- **Inspect the data** with `toktrack recap --json` from any installation. Video export uses the npm command above.

The first export requires Node.js 18 or later. npm installs the renderer and FFmpeg in `~/.toktrack/recap/` for reuse. Only history available in local logs and the toktrack cache is included. SSH sources, prompts and project paths stay out of the video and post.

In December, Overview shows a preview once if you have local usage this year. Press `[c]` to copy the export command, `Esc` to collapse the preview, `[v]` to reopen it or `[x]` to hide it and the footer for the rest of the year.

</details>

## Why toktrack?

| Problem | Solution |
|---------|----------|
| 🗑️ **Claude Code deletes data after 30 days** — your cost history disappears | 💾 **Persistent cache** — history survives even after the CLI deletes its files |
| 📊 **No unified view** — each CLI keeps its own separate data | 🎯 **One dashboard** — Claude Code, Copilot, Codex, Gemini, Qwen, OpenCode, PI Agent, Grok, Cline, omp in one place |
| 🐌 **Re-scanning big histories is slow** | ⚡ **Cached queries in ~0.04s** — instant on every run |

## Features

- **Data Preservation** — Persistent cache keeps your cost history even after a CLI deletes its own session files
- **Multi-CLI Support** — Claude Code, GitHub Copilot CLI, Codex CLI, Gemini CLI, Qwen Code, OpenCode, PI Agent, Antigravity, Grok CLI, Cline, omp in one place
- **TUI Dashboard** — 5 tabs (Overview, Stats, Models, Projects, Audit) with daily/weekly/monthly views
- **Per-Project Breakdown** — the Projects tab shows token & cost usage per project (the session working directory), for CLIs that record one. Drill into any project for its day-by-day, per-model breakdown. Usage from CLIs that don't record a project is grouped under `(no project)`. Press `*` on a project to star it as a root folder: every project under it folds into its row (saved to `~/.toktrack/config.toml` as `project_roots`). Sessions in a git worktree fold into the root of their main repository, even after the worktree is deleted (links are kept in `~/.toktrack/cache/worktree_links.json`). Worktrees are matched through their `.git` link, so this works for any tool. The one tool-specific exception: a T3 Code worktree (`~/.t3/worktrees/<repo>/…`) deleted before toktrack saw it folds into the starred root named `<repo>`, unless another project with that folder name exists outside it. Project details are cached, so they survive past the CLI's 30-day deletion
- **CLI Commands** — `daily`, `weekly`, `monthly`, `stats` with JSON output support
- **Usage Reports** — Shareable text & SVG receipts via `toktrack report`
- **Fast on huge histories** — simd-json + rayon parallel parsing (~3 GiB/s); cached runs in ~0.04s

## Installation

### npx (Recommended)

No Rust toolchain required. Downloads the correct binary for your platform automatically.

```bash
npx toktrack
# or
bunx toktrack
```

### Homebrew (macOS / Linux)

```bash
brew tap mag123c/toktrack
brew install toktrack
```

### Arch Linux (AUR)

```bash
yay -S toktrack-bin
```

[`toktrack-bin`](https://aur.archlinux.org/packages/toktrack-bin) installs the binary from GitHub Releases. It is maintained by the community, so a new version can arrive later than on npm and Homebrew.

### From Source

```bash
cargo install --git https://github.com/mag123c/toktrack
```

### Pre-built Binaries

Download from [GitHub Releases](https://github.com/mag123c/toktrack/releases).

| Platform | Architecture |
|----------|-------------|
| macOS | x64, ARM64 |
| Linux | x64, ARM64 |
| Windows | x64 |

## Quick Start

```bash
# Launch TUI dashboard
npx toktrack

# Get today's cost in JSON
npx toktrack daily --json

# Monthly summary
npx toktrack monthly --json
```

## Usage

### TUI Mode (Default)

```bash
toktrack
```

### CLI Commands

```bash
# Open TUI at specific tab
toktrack daily     # Overview (daily view)
toktrack weekly    # Overview (weekly view)
toktrack monthly   # Overview (monthly view)
toktrack stats     # Stats tab

# JSON output (for scripting)
toktrack daily --json
toktrack weekly --json
toktrack monthly --json
toktrack stats --json

# Usage report (shareable receipt)
toktrack report              # Last 7 days (text)
toktrack report --month      # Last 30 days
toktrack report --days 14    # Last N days
toktrack report --svg        # Text + SVG file

# Data-preservation audit (live on disk vs cache-only)
toktrack audit               # Per-source coverage report
toktrack audit --json        # Machine-readable
```

### Shell Integration

Show today's AI spend right in your prompt, updated after every command:

```
~/projects/api  main  $12.40
❯
```

A few lines of zsh/bash/fish — see **[Shell integration](docs/shell-integration.md)**.

### Remote Codex Sources

toktrack can include Codex session logs from SSH servers by syncing remote JSONL
files into a local snapshot and parsing them with the existing Codex parser. It
uses your existing `ssh`/`rsync` setup and never stores SSH passwords or keys.

Create `~/.toktrack/config.toml`:

```toml
default_remotes = ["devbox"]

[[remotes]]
name = "devbox"
target = "ubuntu@devbox"

[remotes.paths]
codex = "~/.codex/sessions"

[[remotes]]
name = "prod"
target = "prod-alias"

[remotes.paths]
codex = "/home/codex/.codex/sessions"
```

You can also manage the same config from the CLI:

```bash
toktrack remote add devbox ubuntu@devbox --default
toktrack remote add prod prod-alias --codex-path /home/codex/.codex/sessions
toktrack remote default add prod
toktrack remote default remove devbox
toktrack remote remove prod
toktrack remote list
```

By default, commands read local data plus `default_remotes`:

```bash
toktrack report
toktrack daily --json
```

Override the configured defaults when needed:

```bash
toktrack --remote prod report      # local + default_remotes + prod
toktrack --all-remotes stats       # local + every configured remote
toktrack --local-only report       # local only
```

Remote Codex sources appear as `codex@<remote-name>` and use separate cache
files such as `~/.toktrack/cache/codex@devbox_daily.json`.
If a remote sync fails, toktrack warns and continues with local data plus any
existing snapshot/cache for that remote.

### Keyboard Shortcuts

| Key | Action |
|-----|--------|
| `1-5` | Switch tabs directly (incl. Projects, Audit) |
| `Tab` / `Shift+Tab` | Next / Previous tab |
| `j` / `k` or `↑` / `↓` | Scroll up / down |
| `Enter` | Open model breakdown popup (Daily tab) |
| `d` / `w` / `m` | Daily / Weekly / Monthly view (Daily tab) |
| `s` / `S` | Sort by date → cost → tokens / Reverse direction (detail views) |
| `*` | Star / unstar a root folder (Projects tab) |
| `d` / `w` / `m` / `a` | Today / This week / This month / All time spend (Projects tab) |
| `r` | Refresh data |
| `?` | Toggle help |
| `Ctrl+C` | Quit |

## Supported AI CLIs

| CLI | Status | Data Location |
|-----|--------|---------------|
| Claude Code | ✅ | `~/.claude/projects/` |
| GitHub Copilot CLI | ✅ | `~/.copilot/session-state/*/events.jsonl` |
| Codex CLI | ✅ | `~/.codex/sessions/` |
| Gemini CLI | ✅ | `~/.gemini/tmp/*/chats/`, `~/.cache/.gemini/tmp/*/chats/` |
| Qwen Code | ✅ | `~/.qwen/projects/*/chats/`, `~/.qwen/projects/*/subagents/` |
| OpenCode | ✅ | `~/.local/share/opencode/opencode.db` |
| PI Agent | ✅ | `~/.pi/agent/sessions/` |
| Antigravity | ✅ | `~/.gemini/antigravity*/conversations/*.db` |
| Grok CLI | ✅ | `~/.grok/sessions/*/*/updates.jsonl` |
| Cline | ✅ | `~/.cline/data/sessions/*/*.messages.json` |
| [omp](https://github.com/can1357/oh-my-pi) | ✅ | `~/.omp/agent/sessions/`, `~/.omp/profiles/*/agent/sessions/` |

> Costs from sources that don't record their own price (Gemini, Qwen, Codex, Antigravity, GitHub Copilot, and modern Claude logs)
> are computed from [LiteLLM](https://github.com/BerriAI/litellm) API list-price estimates and shown with a `~` marker
> (estimated). For GitHub Copilot CLI, the displayed value is the API-equivalent cost rather than your actual subscription/credit spend.
> Sources that do record their own cost (Grok CLI, Cline, OpenCode, PI Agent, omp, and older Claude logs) have it
> used verbatim rather than estimated. The `~` marker is per source, not per entry: if any one entry in
> a source lacks an upstream cost, the whole source is marked estimated. A Grok turn that reports no
> cost of its own is estimated from the pricing table's Grok rates.
> Pricing works offline via a bundled snapshot when the network is unavailable.
> Most models that LiteLLM has removed from its list are still priced at their last published rates.
> A price change that LiteLLM lists with a start date applies to usage from that date on.
> 1h ephemeral cache writes are billed at their own higher rate, and Claude Code requests made in
> fast mode (`/fast`) are billed at the provider's fast multiplier. Claude Code requests served by
> US-only inference (`inference_geo: us`) are billed at the published 1.1x. Where a vendor charges
> more for long prompts (Haiku 5.5 above 100K, Gemini and Grok above 200K, GPT above 272K), the whole
> request is billed at the higher rates. GitHub Copilot CLI and Grok CLI log only the total of several
> requests, so their usage always gets the base rates. A model LiteLLM has no price for shows `?`
> instead of a cost, so a $0 row is never mistaken for free usage. In `daily`, `weekly` and `monthly`
> `--json`, `has_unpriced_usage: true` marks a model with usage that has no cost counted: its price is
> unknown, it is free, or the CLI itself logged $0, as OpenCode can for usage covered by a subscription.

> Codex service tier costs follow the `thread_settings_applied.thread_settings.service_tier`
> snapshots a session recorded: `priority` (and legacy `fast`), `ultrafast` and `flex` are each
> billed at that tier's published rate, and a missing or unknown tier uses Standard. A tier you
> change while a turn is running applies from the next turn, as in Codex. Subagents that are already
> running switch right away but do not record it, so they are billed at the tier they started with.
> That event is the only place Codex writes the tier, and many sessions contain none of them, so
> usage with no tier on file stays Standard rather than inheriting today's local config. Expect tier
> pricing to show up only for the sessions that recorded it, not for every session you ran in that
> tier. The multiplier comes from LiteLLM's price for the model in that tier, and a model with no published
> rate for the tier stays at Standard. Codex cache writes count as cache tokens, not input, and are
> billed at the model's cache write rate. These are dollar cost estimates, not ChatGPT credit
> balances. Upgrading recalculates dates with available logs while preserving cached history whose
> logs are no longer available.

### Environment Variables

Each source's data directory can be overridden (matching the upstream CLI's own variable):

| Variable | Source | Default |
|----------|--------|---------|
| `CLAUDE_CONFIG_DIR` | Claude Code (root) | `~/.claude` (+ `/projects`) |
| `COPILOT_HOME` | GitHub Copilot CLI | `~/.copilot` (+ `/session-state`) |
| `CODEX_HOME` | Codex CLI (root) | `~/.codex` (+ `/sessions`) |
| `GEMINI_CLI_HOME` | Gemini CLI (home root) | `~` (+ `/.gemini/tmp` and `/.cache/.gemini/tmp`) |
| `ANTIGRAVITY_GEMINI_DIRS` | Antigravity (extra `.gemini`-style roots, additive; toktrack-specific) | Unset (`:`-separated on Unix, `;`-separated on Windows; each scanned for `antigravity*/conversations/*.db`) |
| `QWEN_HOME` | Qwen Code | `~/.qwen` (+ `/projects`, `/tmp`) |
| `OPENCODE_DATA_DIR` / `XDG_DATA_HOME` | OpenCode | `~/.local/share/opencode` |
| `PI_CODING_AGENT_SESSION_DIR` (then `PI_AGENT_DIR`) | PI Agent | `~/.pi/agent/sessions` |
| `GROK_HOME` | Grok CLI | `~/.grok` (+ `/sessions`) |
| `CLINE_SESSION_DATA_DIR` (then `CLINE_DATA_DIR`, `CLINE_DIR`) | Cline | `~/.cline/data/sessions` (`CLINE_DATA_DIR` + `/sessions`, `CLINE_DIR` + `/data/sessions`) |
| `PI_CONFIG_DIR` / `XDG_DATA_HOME` | omp | `~/.omp` (`PI_CONFIG_DIR` replaces `.omp`; `$XDG_DATA_HOME/omp/sessions` if `$XDG_DATA_HOME/omp` exists, not on Windows) |

```bash
export CLAUDE_CONFIG_DIR="/path/to/.claude"
```

Custom pricing can be set in `~/.toktrack/pricing.toml`. Enter every rate in US dollars: token rates as USD per 1M tokens, and `web_search_per_request` / `web_fetch_per_request` (under `[global]`) as USD per request. Rates ending in `_above_200k` replace the base rates for a whole request whose prompt passes 200K tokens. toktrack has no currency setting; all costs are computed, summed and shown in USD.


## Performance

| Run | Time |
|-----|------|
| First run (cold) | **~1.0s** |
| Daily use (cached) | **~0.04s** |

> Measured on Apple Silicon with 2,000+ JSONL files (3.4 GB). The persistent cache means only the current day is recomputed on each run — past days are read straight from cache, so daily use stays instant no matter how large your history grows.
>
> **Why it's fast:** SIMD JSON parsing ([simd-json](https://github.com/simd-lite/simd-json)) + parallel processing ([rayon](https://github.com/rayon-rs/rayon)) = ~3 GiB/s throughput on the cold path.

## Data Preservation

> **The Problem:** You've been using Claude Code for 3 months, spending hundreds of dollars. One day you want to check your total spending — but Claude Code already deleted your session files from 2 months ago. That cost data is gone forever.

**toktrack solves this.** It caches daily cost summaries independently, so your usage history survives even after the CLI deletes the original files.

### CLI Data Retention Policies (The Hidden Risk)

| CLI | Default Retention | Policy |
|-----|-------------------|--------|
| Claude Code | **30 days** | `cleanupPeriodDays` (default: 30) |
| Gemini CLI | **30 days** | `sessionRetention` (default: 30d) |
| Qwen Code | **30 days** (subagent transcripts) | `cleanupPeriodDays` (default: 30) |
| Codex CLI | Unlimited | size-cap only (`max_bytes`) |
| omp | Unlimited | `omp gc --apply` archives sessions idle for `gc.coldArchiveAfterDays` (default: 30) |

### toktrack Cache Structure

```
~/.toktrack/
├── cache/
│   ├── claude-code_daily.json   # Daily cost summaries
│   ├── claude-code_progress.jsonl # Read position per log, safe to delete
│   ├── codex_daily.json
│   ├── codex@devbox_daily.json
│   ├── gemini_daily.json
│   ├── opencode_daily.json
│   ├── pi-agent_daily.json
│   └── worktree_links.json      # Git worktree → main repo, for root folding
├── remotes/
│   └── devbox/codex/sessions/   # Synced remote Codex JSONL snapshots
├── config.toml                  # Optional remotes + starred project roots
└── pricing.json                 # LiteLLM pricing (1h TTL)
```

Past dates in each `*_daily.json` are kept after the CLI deletes its session files. A normal run recomputes only the days since the previous run; an update that improves counting recomputes every day whose session files still exist. Claude Code and Gemini CLI delete session files after 30 days by default, Qwen Code does the same with subagent transcripts, `omp gc --apply` archives sessions idle that long, and Codex session files may be removed to free disk space. For these five, days that old are never replaced by a smaller recount, so your cost history stays in the cache.

### See Exactly What's Preserved

`toktrack audit` shows, per source and per day, whether the data is still **live** (raw session file on disk), **cache-only** (the CLI deleted the raw file — only toktrack still has it), or **missing** (no data — an unused day, or one lost before toktrack first saw it; never claimed as a loss).

```
$ toktrack audit

Data preservation audit (2026-06-08)

  claude-code   2025-12-22 → 2026-06-08
    live (raw on disk):         79 days
    preserved (CLI deleted):    83 days
    no data (unused or lost):    7 days
  ...

  ► 100 days of cost history preserved that your CLIs already deleted.
```

Use `toktrack audit --json` for the full per-day breakdown, or open the **Audit** tab in the TUI (press `4`) for a visual coverage map.

### Disable Claude Code Auto-Deletion

```json
// ~/.claude/settings.json
{
  "cleanupPeriodDays": 9999999999
}
```

### Reset Cache

```bash
rm -rf ~/.toktrack/cache/
```

The next run will rebuild the cache from available session data.

## How It Works

![architecture](assets/architecture.png)

**Cold path** (first run): Full glob scan → parallel SIMD parsing → build cache → aggregate.

**Warm path** (cached): Load cached summaries → parse only recent files (yesterday midnight mtime filter) → merge → aggregate.

> **Deep Dive:** [I Rewrote a Node.js CLI in Rust — It Went from 43s to 1s](https://medium.com/@diehreo/i-rewrote-a-node-js-cli-in-rust-it-went-from-43s-to-1s-c13e38e7fe88) | [한국어](https://mag1c.tistory.com/601)

## Development

```bash
make check    # fmt + clippy + test (pre-commit)
cargo test    # Run tests
cargo bench   # Benchmarks
```

## Roadmap

Now tracking 8 CLIs (Claude Code, Copilot, Codex, Gemini, Qwen Code, OpenCode, PI Agent, Antigravity) — see [Supported AI CLIs](#supported-ai-clis). Planned: live/burn-rate monitoring, MCP server / statusline, more CLIs (Goose, Amp, Kimi).

## Contributing

Issues and PRs welcome!

```bash
make check  # Run before PR
```

## Star History

<a href="https://www.star-history.com/#mag123c/toktrack&Date">
 <picture>
   <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=mag123c/toktrack&type=Date&theme=dark" />
   <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=mag123c/toktrack&type=Date" />
   <img alt="Star History Chart" src="https://api.star-history.com/svg?repos=mag123c/toktrack&type=Date" />
 </picture>
</a>

## License

MIT

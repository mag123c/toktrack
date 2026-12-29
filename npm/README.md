# toktrack

[![CI](https://github.com/mag123c/toktrack/actions/workflows/ci.yml/badge.svg)](https://github.com/mag123c/toktrack/actions/workflows/ci.yml)
[![npm](https://img.shields.io/npm/v/toktrack)](https://www.npmjs.com/package/toktrack)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://github.com/mag123c/toktrack/blob/main/LICENSE)

Ultra-fast token & cost tracker for Claude Code, GitHub Copilot CLI, Codex CLI, Gemini CLI, Qwen Code, OpenCode, PI Agent, Antigravity, Grok CLI, Cline, and omp. Built with Rust for ultra-fast performance (simd-json + rayon).

> **⚠️ Did you know?** Claude Code **deletes your session data after 30 days** by default. Once deleted, your token usage and cost history are gone forever — unless you preserve them.

![toktrack overview](https://raw.githubusercontent.com/mag123c/toktrack/main/assets/demo.gif)

## Your year in AI coding

<p align="center">
  <a href="https://github.com/user-attachments/assets/19fb3540-29fc-4cfa-bd5c-dd10eb80c020">
    <picture>
      <source media="(max-width: 600px)" srcset="https://raw.githubusercontent.com/mag123c/toktrack/main/assets/recap-mobile.gif">
      <img src="https://raw.githubusercontent.com/mag123c/toktrack/main/assets/recap-preview.gif" alt="Watch a toktrack recap showing 178.69B tokens including cache, Claude Code in first place and 342 active days">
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
| 🐌 **Existing tools are slow** — 40+ seconds | ⚡ **1000x faster** — cached queries in ~0.04s |
| 🗑️ **Claude Code deletes data after 30 days** | 💾 **Persistent cache** — history survives |
| 📊 **No unified view** — each CLI has separate data | 🎯 **One dashboard** — all CLIs in one place |

## Installation

```bash
# No installation required
npx toktrack

# Or install globally
npm install -g toktrack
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

## Features

- **Ultra-Fast Parsing** — simd-json + rayon parallel processing (~3 GiB/s throughput)
- **TUI Dashboard** — 5 tabs (Overview, Stats, Models, Projects, Audit) with daily/weekly/monthly views
- **Per-Project Breakdown** — the Projects tab shows token & cost usage per project (the session working directory), for CLIs that record one. Drill into any project for its day-by-day, per-model breakdown. Usage from CLIs that don't record a project is grouped under `(no project)`. Project details are cached, so they survive past the CLI's 30-day deletion
- **Multi-CLI Support** — Claude Code, GitHub Copilot CLI, Codex CLI, Gemini CLI, Qwen Code, OpenCode, PI Agent, Antigravity, Grok CLI, Cline, omp
- **CLI Commands** — `daily`, `weekly`, `monthly`, `stats` with JSON output
- **Data Preservation** — Cached daily summaries survive CLI data deletion

## Supported AI CLIs

| CLI | Data Location |
|-----|---------------|
| Claude Code | `~/.claude/projects/` |
| GitHub Copilot CLI | `~/.copilot/session-state/*/events.jsonl` |
| Codex CLI | `~/.codex/sessions/` |
| Gemini CLI | `~/.gemini/tmp/*/chats/`, `~/.cache/.gemini/tmp/*/chats/` |
| Qwen Code | `~/.qwen/projects/*/chats/`, `~/.qwen/projects/*/subagents/` |
| OpenCode | `~/.local/share/opencode/opencode.db` |
| PI Agent | `~/.pi/agent/sessions/` |
| Antigravity | `~/.gemini/antigravity*/conversations/*.db` |
| Grok CLI | `~/.grok/sessions/*/*/updates.jsonl` |
| Cline | `~/.cline/data/sessions/*/*.messages.json` |
| omp | `~/.omp/agent/sessions/` |

## Supported Platforms

| Platform | Architecture |
|----------|-------------|
| macOS | x64, ARM64 |
| Linux | x64, ARM64 |
| Windows | x64 |

## Quick Usage

```bash
# Launch TUI dashboard
npx toktrack

# JSON output for scripting
npx toktrack daily --json
npx toktrack stats --json
```

## Performance

| Tool | Time | Speedup |
|------|------|---------|
| Existing tools | 40s+ | baseline |
| **toktrack** (cold) | **~1.0s** | **40x faster** |
| **toktrack** (cached) | **~0.04s** | **1000x faster** |

> Measured on Apple Silicon with 2,000+ JSONL files (3.4 GB).

## Links

- [GitHub](https://github.com/mag123c/toktrack)
- [Documentation](https://github.com/mag123c/toktrack#readme)
- [Releases](https://github.com/mag123c/toktrack/releases)
- [Changelog](https://github.com/mag123c/toktrack/blob/main/CHANGELOG.md)

## License

MIT

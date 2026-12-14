# toktrack

[![CI](https://github.com/mag123c/toktrack/actions/workflows/ci.yml/badge.svg)](https://github.com/mag123c/toktrack/actions/workflows/ci.yml)
[![npm](https://img.shields.io/npm/v/toktrack)](https://www.npmjs.com/package/toktrack)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://github.com/mag123c/toktrack/blob/main/LICENSE)

Ultra-fast token & cost tracker for Claude Code, GitHub Copilot CLI, Codex CLI, Gemini CLI, Qwen Code, OpenCode, PI Agent, Antigravity, Grok CLI, and Cline. Built with Rust for ultra-fast performance (simd-json + rayon).

> **⚠️ Did you know?** Claude Code **deletes your session data after 30 days** by default. Once deleted, your token usage and cost history are gone forever — unless you preserve them.

![toktrack overview](https://raw.githubusercontent.com/mag123c/toktrack/main/assets/demo.gif)

## Your year in AI coding

```bash
npx toktrack recap
```

Save a 15-second vertical video to `toktrack-<year>-recap.mp4` in the current directory. It shows tokens including cache, estimated API cost, your top tools and your activity calendar. Costs reflect available pricing and may differ from your bill.

After saving the video, toktrack shows a draft post based on your usage in the terminal. Press `[c]` to copy the post, `[f]` to show the file, `[p]` to preview the video or `[q]` to quit. Nothing is posted automatically.

- Run `npx toktrack recap --hide-cost` to leave cost out of both the video and the post.
- Add `--no-share` to exit after saving. The menu is skipped in CI and when input or output is redirected.

In December, Overview opens a recap preview once if you have local usage this year. Press `c` to copy `npx toktrack@latest recap`, then run it in your shell to save the video. Press `Esc` to collapse the preview to the footer, `v` to reopen it, or `x` to hide both for the rest of the year.

- Use the `@latest` command if your installation predates video export.
- Use `npx toktrack recap --year 2025 -o my-2025.mp4` for a previous year. Existing files are preserved.
- The first export uses npm to install the pinned renderer and FFmpeg in `~/.toktrack/recap/` (Node.js 18+). Later exports reuse them.
- Rendering happens locally. The recap excludes SSH sources, prompts and project paths. It can only include history still available in local logs or the toktrack cache.
- For the underlying data, run `toktrack recap --json` with any installation. For video, use the npm command above.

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

## Features

- **Ultra-Fast Parsing** — simd-json + rayon parallel processing (~3 GiB/s throughput)
- **TUI Dashboard** — 5 tabs (Overview, Stats, Models, Projects, Audit) with daily/weekly/monthly views
- **Per-Project Breakdown** — the Projects tab shows token & cost usage per project (the session working directory), for CLIs that record one. Drill into any project for its day-by-day, per-model breakdown. Usage from CLIs that don't record a project is grouped under `(no project)`. Project details are cached, so they survive past the CLI's 30-day deletion
- **Multi-CLI Support** — Claude Code, GitHub Copilot CLI, Codex CLI, Gemini CLI, Qwen Code, OpenCode, PI Agent, Antigravity, Grok CLI, Cline
- **CLI Commands** — `daily`, `weekly`, `monthly`, `stats` with JSON output
- **Data Preservation** — Cached daily summaries survive CLI data deletion

## Supported AI CLIs

| CLI | Data Location |
|-----|---------------|
| Claude Code | `~/.claude/projects/` |
| GitHub Copilot CLI | `~/.copilot/session-state/*/events.jsonl` |
| Codex CLI | `~/.codex/sessions/` |
| Gemini CLI | `~/.gemini/tmp/*/chats/` |
| Qwen Code | `~/.qwen/tmp/*/chats/` |
| OpenCode | `~/.local/share/opencode/storage/message/` |
| PI Agent | `~/.pi/agent/sessions/` |
| Antigravity | `~/.gemini/antigravity*/conversations/*.db` |
| Grok CLI | `~/.grok/sessions/*/*/updates.jsonl` |
| Cline | `~/.cline/data/sessions/*/*.messages.json` |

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

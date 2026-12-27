# Parser fixtures

Fixtures pin each source's on-disk format so upstream schema drift is caught by
tests rather than silently mis-counting in production.

## Token-semantics contract (v2)

Every parser must populate `UsageEntry` per this contract (see `src/types/usage.rs`):

| field | meaning |
|-------|---------|
| `input_tokens` | billable **non-cached** input (excludes `cache_read_tokens`) |
| `cache_read_tokens` | cached input read |
| `cache_creation_tokens` | cache write |
| `output_tokens` | **visible** output only (excludes reasoning) |
| `reasoning_tokens` | hidden/reasoning output |
| `reported_total_tokens` | upstream-reported total, reconciliation only (not summed, not priced) |

Invariants asserted by tests:
- `total_tokens() = input + output + cache_read + cache_creation + reasoning`
- where `reported_total_tokens` is `Some`, it must equal `total_tokens()`

## Provenance & sanitization

Fixtures derived from real local data have **all message content, file paths,
project names, git branches, and identifiers redacted** — only the usage/token
structure is preserved.

| source | fixture(s) | provenance |
|--------|-----------|------------|
| Claude | `claude-sample.jsonl`, `claude/real-shape-session.jsonl` | real-shape from `~/.claude/projects` (sanitized); covers cache TTL 5m/1h, web_search, and fields toktrack ignores (`web_fetch_requests`, `service_tier`, `iterations`) |
| Codex | `codex/*.jsonl` | token_count delta sessions, session_meta provider; `real-shape-token-count.jsonl` is the current upstream shape (reasoning/cache-write counters, rate_limits) |
| Gemini | `gemini/tmp*/chats/*` | legacy `.json` + streaming `.jsonl`; `total` reconciles with `total_tokens()` (input excludes cached) |
| Qwen | `qwen/proj/chats/*.jsonl` | Gemini CLI fork — identical format; parsed by the same parser with source "qwen" |
| Qwen ≥ 0.32 | `qwen_relocated/projects/*/{chats,chats/archive,subagents}/` | **written from the upstream source, not captured from a real log** (Qwen Code 0.32.0). Subagent lines and sidecars follow `packages/core/src/agents/agent-transcript.ts` and `tools/agent/agent.ts`: no `model` on the line, `model` in `agent-<id>.meta.json` for the background run, only `persistedCliFlags.model` for the foreground run, plus a `.jsonl.stream` temp file that must not be read. The archive path and the fork copy (same `uuid`, new `sessionId`, `forkedFrom`) follow `services/sessionService.ts`. Token values are synthetic |
| OpenCode | `opencode/...`, in-test SQLite | message rows with reasoning + cache + cost |
| PI Agent | `pi_agent/*.jsonl` | assistant usage; nested `cost.total` |
| Grok | `grok/sessions/*/*/updates.jsonl` | real-shape from `~/.grok` (grok 1.0.5, sanitized ids/paths, token+cost values verbatim); only `_x.ai/session/update` + `sessionUpdate == "turn_completed"` is usage. Includes `session/update` noise lines whose `_meta.totalTokens` (4146/13497/71784) is a **running context-window size, not usage** — a canary against summing it. Also covers the three project-attribution paths (`summary.json` cwd, `.cwd` sidecar, percent-decoded dir name) and multi-model `modelUsage` fan-out |
| Cline | `cline/sessions/<id>/<id>.messages.json` (+ `<id>.json`) | real-shape from `~/.cline/data` (Cline 4.1.26, sanitized ids/paths/content, token+cost values verbatim for `aaaaa` and `msg_cachewrite`). `inputTokens` **includes** cache reads and writes: `aaaaa` non-cached input sums to the session `tokensIn` (6453). Synthetic edge cases: missing `cost`, missing `modelInfo`/`ts` (session-record fallback), no session record, cache > input (nesting drift), no metrics, all-zero metrics, truncated file, empty `messages`. Seeded sessions: `fffff` is a fork of `aaaaa` (messages before `metadata.fork.forkedAt` are the parent's copies and are skipped), `ggggg` is an import (messages before `metadata.importedFrom.importedAt` are skipped, including their `cost: 0`). Subagents: `kkkkk` is a forked root with `agent_abc.messages.json` beside it — the subagent file has no record of its own, inherits the root's `<root>.json` (project/model/provider, and `started_at` for its `ts`-less message), and gets request id `<root>/<stem>` so its message ids (one repeats the root's) never merge in dedup; the root's own pre-fork message is skipped. Compaction `usageBefore` is deliberately not counted, so there is no fixture for it |
| omp | `omp/sessions/<project>/*.jsonl` (+ nested agents) | synthetic, in the shape of real omp sessions (format version 3). Session 1 has a call with reasoning and 1h cache writes, a `model_usage` title call, and lines that must not count: a `task` result rolling up subagent usage, a cancelled request with zeros, a message without an id, a truncated line. Session 2 is a fork that copies two of its calls. `Scout.jsonl` and `__advisor.jsonl` are a subagent and its advisor |

## Schema drift canary

`test_claude_usage_schema_has_no_unknown_fields` and
`test_codex_token_usage_schema_has_no_unknown_fields` deserialize every usage
object through a `deny_unknown_fields` mirror. They read the fixtures always,
plus the five newest real session files under `~/.claude/projects` and
`~/.codex/sessions` when the machine has them — so a developer running
`cargo test` sees upstream drift the same week it ships, while CI (no session
data) still checks the fixtures. A failure names the new field; decide whether it
affects cost, then add it to the mirror and, if it does, to the parser struct.

## Notes
- Grok `costUsdTicks` is cost in units of 1e-10 USD; see `COST_USD_TICKS_PER_USD`
  in `src/parsers/grok.rs` for why the reported figure is preferred over the
  pricing table. Fixture costs ($0.110870/$0.132250/$0.160058) reproduce the
  LiteLLM `xai/grok-4.6` rates exactly. The field is optional: a record without
  it must stay unpriced rather than become an exact $0.00.
- The Grok fixture set also covers a POSIX-encoded session directory
  (`%2Fhome%2Fme%2Fproj`, the macOS/Linux shape), a turn with no `_meta` so the
  dedup hash falls back to `prompt_id`, a turn whose `usage` omits
  `costUsdTicks`, a half-written final line, a malformed mid-file line,
  `usage: null`, an empty session file, and a session whose final line is both
  malformed and newline-terminated. The trailing newline is load-bearing: the
  POSIX fixture deliberately has **none** (its last line is still being
  written), the corrupt-final-line fixture deliberately has **one** (its last
  line is lost usage). Re-saving either with the opposite terminator changes
  what the parser reports.
  Cost figures across the Grok fixtures are not uniform: the three real-session
  turns and the two added later (the POSIX one and the corrupt-final-line one)
  are derived from the snapshot rates, while the older synthetic turns in
  `D%3A%5Cproj%5Cbeta` and the multi-model session carry arbitrary tick values.
  Do not read rates back out of the fixture set as a whole.
- Claude `usage.server_tool_use.web_fetch_requests` — captured into
  `UsageEntry.web_fetch_requests`. No LiteLLM price exists, so it is priced only
  via a custom `global.web_fetch_per_request` override (else $0).

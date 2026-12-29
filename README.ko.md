# toktrack

[![CI](https://github.com/mag123c/toktrack/actions/workflows/ci.yml/badge.svg)](https://github.com/mag123c/toktrack/actions/workflows/ci.yml)
[![npm](https://img.shields.io/npm/v/toktrack)](https://www.npmjs.com/package/toktrack)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

[English](README.md) | **한국어**

> **⚠️ 알고 계셨나요?** Claude Code는 **기본적으로 30일 후 세션 데이터를 삭제**합니다. 삭제되면 토큰 사용량과 비용 기록은 영원히 사라집니다 — 보존하지 않는 한.

**비용 기록을 절대 잃지 않는 토큰 & 비용 트래커.** 대부분의 도구는 매 실행마다 CLI 세션 파일을 다시 읽습니다 — 그래서 Claude Code가 30일 후 파일을 삭제하면 비용 기록도 함께 사라집니다. toktrack은 **영구 캐시**를 유지해 기록이 살아남습니다.

**모든 AI 코딩 CLI**의 사용량을 한 곳에서 — Claude Code, GitHub Copilot CLI, Codex CLI, Gemini CLI, Qwen Code, OpenCode, PI Agent, Antigravity, Grok CLI, Cline, omp 통합 대시보드. Rust 기반이라 대용량 기록에서도 빠릅니다 (simd-json + rayon).

![toktrack overview](assets/demo.gif)

## 연간 리캡 영상

<p align="center">
  <a href="https://github.com/user-attachments/assets/19fb3540-29fc-4cfa-bd5c-dd10eb80c020">
    <picture>
      <source media="(max-width: 600px)" srcset="assets/recap-mobile.gif">
      <img src="assets/recap-preview.gif" alt="캐시 포함 토큰 178.69B, 사용량 1위 Claude Code, 활동일 342일을 보여 주는 toktrack 리캡 재생">
    </picture>
  </a>
</p>

이 컴퓨터에 남은 AI 코딩 기록으로 **내 15초 리캡 영상을 만들어 보세요.** 기록은 외부로 전송하지 않습니다.

```bash
npx toktrack@latest recap
```

영상의 API 비용 추정치는 실제 청구액과 다를 수 있습니다. 명령어에 `--hide-cost`를 추가하면 영상과 게시글 초안에서 비용을 모두 뺍니다.

<details>
<summary>전체 영상 재생 (15초, 소리 포함)</summary>

[소리와 함께 15초 영상 전체 보기](https://github.com/user-attachments/assets/19fb3540-29fc-4cfa-bd5c-dd10eb80c020)

</details>

<details>
<summary>저장 옵션, 단축키와 포함되는 데이터</summary>

현재 폴더에 `toktrack-<연도>-recap.mp4`라는 이름으로 세로 영상을 저장합니다. 기존 파일은 덮어쓰지 않습니다. 저장 후 `[c]`로 영문 게시글 초안을 복사하고 `[f]`로 저장 위치를 열거나 `[p]`로 영상을 재생하세요. `[q]`를 누르면 종료합니다. 글이나 영상을 자동으로 게시하지 않습니다.

- **연도와 파일 이름을 지정하려면** `npx toktrack@latest recap --year 2025 -o my-2025.mp4`를 실행하세요.
- **저장 후 바로 종료하려면** `--no-share`를 추가하세요. CI에서 실행하거나 입출력을 리디렉션하면 메뉴를 자동으로 건너뜁니다.
- **집계 데이터만 보려면** 설치 방식과 관계없이 `toktrack recap --json`을 실행하세요. 영상은 위의 npm 명령으로 만드세요.

처음 영상을 만들 때는 Node.js 18 이상이 필요합니다. npm이 렌더링 도구와 FFmpeg를 `~/.toktrack/recap/`에 설치하며, 다음부터는 그대로 사용합니다. 로컬 로그와 toktrack 캐시에 남은 기록만 집계합니다. SSH 원격 기록, 프롬프트, 프로젝트 경로는 영상과 게시글에 포함하지 않습니다.

올해 이 컴퓨터에서 사용한 기록이 있으면 12월에 Overview를 처음 열 때 미리보기가 한 번 뜹니다. `[c]`로 영상 생성 명령을 복사하세요. `Esc`로 안내를 하단에 접고 `[v]`로 다시 열 수 있습니다. `[x]`를 누르면 올해는 하단 안내까지 숨깁니다.

</details>

## 왜 toktrack인가?

| 문제 | 해결책 |
|------|--------|
| 🗑️ **Claude Code 30일 후 데이터 삭제** — 비용 기록 사라짐 | 💾 **영구 캐시** — CLI가 파일을 삭제해도 기록 유지 |
| 📊 **통합 뷰 없음** — CLI별로 데이터 분산 | 🎯 **원 대시보드** — Claude Code, Copilot, Codex, Gemini, Qwen, OpenCode, PI Agent, Grok, Cline, omp 통합 |
| 🐌 **대용량 기록 재스캔이 느림** | ⚡ **캐시 시 ~0.04초** — 매 실행 즉시 |

## 주요 기능

- **데이터 보존** — 영구 캐시로 CLI가 세션 파일을 삭제한 뒤에도 비용 기록 유지
- **멀티 CLI 지원** — Claude Code, GitHub Copilot CLI, Codex CLI, Gemini CLI, Qwen Code, OpenCode, PI Agent, Antigravity, Grok CLI, Cline, omp 한 곳에서
- **TUI 대시보드** — 5개 탭 (Overview, Stats, Models, Projects, Audit), 일별/주별/월별 뷰
- **프로젝트별 분석** — Projects 탭에서 프로젝트(세션 작업 디렉토리)별 토큰/비용 표시 (기록하는 CLI 한정). 프로젝트를 열면 일별·모델별 분석으로 드릴다운. 프로젝트를 기록하지 않는 CLI는 `(no project)`로 묶임. 프로젝트에서 `*`를 누르면 루트 폴더로 지정되어 하위 프로젝트가 그 행으로 합쳐지고(`~/.toktrack/config.toml`의 `project_roots`에 저장), git worktree에서 실행한 세션은 worktree가 삭제된 뒤에도 메인 저장소의 루트로 합쳐짐(링크는 `~/.toktrack/cache/worktree_links.json`에 보관). worktree는 `.git` 링크로 연결되므로 어떤 도구에서든 동작함. 유일한 도구별 예외: toktrack이 보기 전에 삭제된 T3 Code worktree(`~/.t3/worktrees/<repo>/…`)는 `<repo>`라는 이름의 루트로 합쳐지되, 같은 폴더 이름의 다른 프로젝트가 그 루트 밖에 있으면 합쳐지지 않음. 프로젝트 상세는 캐시되므로 CLI의 30일 삭제 후에도 유지
- **CLI 명령어** — `daily`, `weekly`, `monthly`, `stats` (JSON 출력 지원)
- **사용량 리포트** — 공유 가능한 텍스트 & SVG 영수증 (`toktrack report`)
- **대용량에서도 빠름** — simd-json + rayon 병렬 파싱 (~3 GiB/s), 캐시 시 ~0.04초

## 설치

### npx (권장)

Rust 툴체인 불필요. 플랫폼에 맞는 바이너리를 자동으로 다운로드합니다.

```bash
npx toktrack
# 또는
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

[`toktrack-bin`](https://aur.archlinux.org/packages/toktrack-bin)은 GitHub Releases의 바이너리를 설치합니다. 커뮤니티에서 관리하는 패키지라 새 버전이 npm과 Homebrew보다 늦게 올라올 수 있습니다.

### 소스에서 설치

```bash
cargo install --git https://github.com/mag123c/toktrack
```

### 미리 빌드된 바이너리

[GitHub Releases](https://github.com/mag123c/toktrack/releases)에서 다운로드하세요.

| 플랫폼 | 아키텍처 |
|---------|----------|
| macOS | x64, ARM64 |
| Linux | x64, ARM64 |
| Windows | x64 |

## 빠른 시작

```bash
# TUI 대시보드 실행
npx toktrack

# 오늘의 비용을 JSON으로 확인
npx toktrack daily --json

# 월별 요약
npx toktrack monthly --json
```

## 사용법

### TUI 모드 (기본)

```bash
toktrack
```

### CLI 명령어

```bash
# 특정 탭으로 TUI 열기
toktrack daily     # Overview (일별 보기)
toktrack weekly    # Overview (주별 보기)
toktrack monthly   # Overview (월별 보기)
toktrack stats     # Stats 탭

# JSON 출력 (스크립팅용)
toktrack daily --json
toktrack weekly --json
toktrack monthly --json
toktrack stats --json

# 사용량 리포트 (공유용 영수증)
toktrack report              # 최근 7일 (텍스트)
toktrack report --month      # 최근 30일
toktrack report --days 14    # 최근 N일
toktrack report --svg        # 텍스트 + SVG 파일

# 데이터 보존 감사 (디스크에 살아있음 vs 캐시에만 있음)
toktrack audit               # 소스별 커버리지 리포트
toktrack audit --json        # 머신 리더블
```

### 셸 통합

오늘의 AI 지출을 프롬프트에 바로 표시 (명령마다 갱신):

```
~/projects/api  main  $12.40
❯
```

zsh/bash/fish 몇 줄이면 됩니다 — **[셸 통합 가이드](docs/shell-integration.md)** 참고.

### 키보드 단축키

| 키 | 동작 |
|-----|--------|
| `1-5` | 탭 직접 전환 (Projects, Audit 포함) |
| `Tab` / `Shift+Tab` | 다음 / 이전 탭 |
| `j` / `k` 또는 `↑` / `↓` | 위 / 아래 스크롤 |
| `Enter` | 모델 상세 팝업 열기 (Daily 탭) |
| `d` / `w` / `m` | 일별 / 주별 / 월별 보기 (Daily 탭) |
| `d` / `w` / `m` / `a` | 오늘 / 이번 주 / 이번 달 / 전체 사용량 (Projects 탭) |
| `s` / `S` | 정렬 기준 (날짜 → 비용 → 토큰) / 방향 반전 (상세 보기) |
| `r` | 데이터 새로고침 |
| `?` | 도움말 토글 |
| `Ctrl+C` | 종료 |

## 지원하는 AI CLI

| CLI | 상태 | 데이터 위치 |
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

> 자체 비용을 기록하지 않는 소스(Gemini, Qwen, Codex, Antigravity, GitHub Copilot, 최신 Claude 로그)의 비용은
> [LiteLLM](https://github.com/BerriAI/litellm) API 단가 추정치로 계산되며 `~` 마커(추정치)로 표시됩니다.
> GitHub Copilot CLI의 경우, 표시되는 값은 실제 구독료나 크레딧 소모량이 아니라 API 상응 비용입니다.
> 자체 비용을 기록하는 소스(Grok CLI, Cline, OpenCode, PI Agent, omp, 구버전 Claude 로그)는 그 값을 그대로 사용하므로
> 추정치가 아닙니다. `~` 마커는 엔트리 단위가 아니라 소스 단위라서, 한 소스 안에서 상위 비용이 없는 엔트리가
> 하나라도 있으면 그 소스 전체가 추정치로 표시됩니다. 자체 비용을 보고하지 않은 Grok 턴은 가격표의 Grok
> 단가로 추정합니다.
> 네트워크가 없을 때도 번들된 스냅샷으로 가격 계산이 동작합니다.
> LiteLLM이 목록에서 지운 모델도 대부분 마지막으로 공개된 가격으로 계속 계산합니다.
> LiteLLM에 시작 날짜와 함께 올라온 가격 변경은 그 날짜 이후의 사용량부터 적용합니다.
> 1시간 캐시 쓰기는 별도의 높은 단가로, Claude Code의 fast 모드(`/fast`) 요청은 제공사 fast 배수로 계산됩니다.
> Claude Code의 미국 전용 추론(`inference_geo: us`) 요청은 공개된 1.1배로 계산합니다.
> 긴 프롬프트를 비싸게 받는 모델(Haiku 5.5는 100K, Gemini와 Grok은 200K, GPT는 272K 초과)은 요청 전체를
> 높은 단가로 계산합니다. GitHub Copilot CLI와 Grok CLI 로그에는 여러 요청의 합계만 있어 항상 기본 단가로
> 계산합니다.
> LiteLLM에 가격이 없는 모델은 비용 자리에 `?`가 떠서 $0을 무료 사용으로 오해하지 않게 합니다.
> `daily`, `weekly`, `monthly`의 `--json` 출력에서는 비용이 잡히지 않은 사용량이 있는 모델에
> `has_unpriced_usage: true`가 붙습니다. 가격을 모르거나, 무료이거나, 구독으로 쓴 OpenCode처럼 CLI가 직접
> $0으로 기록한 경우입니다.

> Codex의 등급별 비용은 세션에 기록된 `thread_settings_applied.thread_settings.service_tier`
> 스냅샷을 따릅니다. `priority`(와 구버전 값 `fast`), `ultrafast`, `flex`는 각각 그 등급의 공개 단가로
> 계산되고, 등급이 없거나 모르는 값이면 Standard로 계산됩니다. 턴이 도는 중에 등급을 바꾸면 Codex와 똑같이
> 다음 턴부터 그 등급으로 계산합니다. 이미 돌고 있는 하위 에이전트는 바로 새 등급을 쓰지만 로그에 남기지
> 않아서, 시작할 때의 등급으로 계산합니다. Codex가 tier를 남기는 자리는 이 이벤트뿐이고 이 이벤트가 하나도 없는
> 세션도 많아서, tier 기록이 없는 사용량은 현재 로컬 설정을 끌어다 쓰지 않고 Standard로 남습니다. 해당
> 등급으로 돌린 모든 세션이 아니라 tier를 기록한 세션에만 등급 단가가 붙는다고 보시면 됩니다. 배수는
> LiteLLM에 있는 그 모델의 등급 단가에서 나오며, 그 등급의 공개 단가가 없는 모델은 Standard로 둡니다. Codex의
> 캐시 쓰기는 입력이 아니라 캐시 토큰으로 세고, 그 모델의 캐시 쓰기 단가로 계산합니다. 이 값들은 달러 기준
> 추정치이지 ChatGPT 크레딧 잔액이 아닙니다. 업그레이드하면 로그가 남아 있는 날짜는 다시 계산하고, 로그가
> 사라진 날짜의 캐시 기록은 그대로 보존합니다.

### 환경 변수

각 소스의 데이터 디렉터리는 상위 CLI가 쓰는 변수명으로 재지정할 수 있습니다:

| 변수 | 소스 | 기본값 |
|------|------|--------|
| `CLAUDE_CONFIG_DIR` | Claude Code (루트) | `~/.claude` (+ `/projects`) |
| `COPILOT_HOME` | GitHub Copilot CLI | `~/.copilot` (+ `/session-state`) |
| `CODEX_HOME` | Codex CLI (루트) | `~/.codex` (+ `/sessions`) |
| `GEMINI_CLI_HOME` | Gemini CLI (홈 루트) | `~` (+ `/.gemini/tmp`, `/.cache/.gemini/tmp`) |
| `ANTIGRAVITY_GEMINI_DIRS` | Antigravity (추가 `.gemini` 동급 루트, 기본 경로에 합산 · toktrack 전용) | 미설정 (Unix `:`, Windows `;` 구분; 각 경로 아래 `antigravity*/conversations/*.db` 탐색) |
| `QWEN_HOME` | Qwen Code | `~/.qwen` (+ `/projects`, `/tmp`) |
| `OPENCODE_DATA_DIR` / `XDG_DATA_HOME` | OpenCode | `~/.local/share/opencode` |
| `PI_CODING_AGENT_SESSION_DIR` (이후 `PI_AGENT_DIR`) | PI Agent | `~/.pi/agent/sessions` |
| `GROK_HOME` | Grok CLI | `~/.grok` (+ `/sessions`) |
| `CLINE_SESSION_DATA_DIR` (그다음 `CLINE_DATA_DIR`, `CLINE_DIR`) | Cline | `~/.cline/data/sessions` (`CLINE_DATA_DIR` + `/sessions`, `CLINE_DIR` + `/data/sessions`) |
| `PI_CONFIG_DIR` / `XDG_DATA_HOME` | omp | `~/.omp` (`PI_CONFIG_DIR`는 `.omp`를 대체; `$XDG_DATA_HOME/omp`가 있으면 `$XDG_DATA_HOME/omp/sessions`, Windows 제외) |

```bash
export CLAUDE_CONFIG_DIR="/path/to/.claude"
```

커스텀 가격은 `~/.toktrack/pricing.toml`에 설정할 수 있습니다. 모든 단가는 미국 달러로 입력합니다. 토큰 단가는 100만 토큰당 USD, `[global]` 아래의 `web_search_per_request`와 `web_fetch_per_request`는 요청당 USD입니다. 이름이 `_above_200k`로 끝나는 단가는 프롬프트가 200K 토큰을 넘는 요청 전체에 기본 단가 대신 적용합니다. toktrack에는 통화 설정이 없으며, 모든 비용은 USD로 계산·합산·표시됩니다.

## 성능

| 실행 | 시간 |
|------|------|
| 첫 실행 (콜드) | **~1.0초** |
| 일상 사용 (캐시) | **~0.04초** |

> Apple Silicon 기준, 2,000+ JSONL 파일 (3.4 GB). 영구 캐시 덕분에 매 실행 시 현재 날짜만 재계산하고 지난 날짜는 캐시에서 바로 읽으므로, 기록이 아무리 커져도 일상 사용은 즉시 끝납니다.
>
> **왜 빠른가?** SIMD JSON 파싱 ([simd-json](https://github.com/simd-lite/simd-json)) + 병렬 처리 ([rayon](https://github.com/rayon-rs/rayon)) = 콜드 경로에서 ~3 GiB/s 처리량.

## 데이터 보존

> **문제 상황:** Claude Code를 3개월간 사용하며 수십만 원을 썼습니다. 어느 날 총 지출을 확인하려는데 — 2개월 전 세션 파일이 이미 삭제되었습니다. 그 비용 데이터는 영원히 사라졌습니다.

**toktrack이 이를 해결합니다.** 일별 비용 요약을 독립적으로 캐시하므로, CLI가 원본 파일을 삭제한 후에도 사용 기록이 보존됩니다.

### CLI별 데이터 보존 정책 (숨겨진 위험)

| CLI | 기본 보존 기간 | 정책 |
|-----|----------------|------|
| Claude Code | **30일** | `cleanupPeriodDays` (기본값: 30) |
| Gemini CLI | **30일** | `sessionRetention` (기본값: 30d) |
| Qwen Code | **30일** (하위 에이전트 기록) | `cleanupPeriodDays` (기본값: 30) |
| Codex CLI | 무제한 | 용량 제한만 (`max_bytes`) |
| omp | 무제한 | `omp gc --apply` 실행 시 `gc.coldArchiveAfterDays`(기본값: 30)일 넘게 쓰지 않은 세션을 보관 처리 |

### toktrack 캐시 구조

```
~/.toktrack/
├── cache/
│   ├── claude-code_daily.json   # 일별 비용 요약
│   ├── claude-code_progress.jsonl # 로그별로 읽은 위치, 지워도 안전
│   ├── codex_daily.json
│   ├── codex@devbox_daily.json
│   ├── gemini_daily.json
│   ├── opencode_daily.json
│   ├── pi-agent_daily.json
│   └── worktree_links.json      # git worktree → 메인 저장소 (루트 폴더 합산용)
├── remotes/
│   └── devbox/codex/sessions/   # 동기화된 원격 Codex JSONL 스냅샷
├── config.toml                  # 선택: 원격 소스 설정
└── pricing.json                 # LiteLLM 가격 정보 (1시간 TTL)
```

각 `*_daily.json`의 지난 날짜 데이터는 CLI가 세션 파일을 삭제한 뒤에도 유지됩니다. 평소에는 이전 실행 이후의 날짜만 재계산하고, 집계 방식을 개선한 업데이트 후에는 세션 파일이 남아 있는 모든 날짜를 재계산합니다. Claude Code와 Gemini CLI는 기본적으로 30일이 지난 세션 파일을 삭제하고, Qwen Code는 하위 에이전트 기록을 같은 방식으로 삭제하며, `omp gc --apply`는 30일 넘게 쓰지 않은 세션을 보관 처리하고, Codex 세션 파일은 디스크 공간을 확보하려고 지울 수 있습니다. 그래서 이 다섯 CLI의 30일 이상 지난 날짜는 더 작은 재계산 결과로 대체되지 않으며, 비용 기록이 캐시에 그대로 남습니다.

### 무엇이 보존됐는지 직접 확인

`toktrack audit`는 소스별·날짜별로 데이터가 아직 **live**(raw 세션 파일이 디스크에 존재)인지, **cache-only**(CLI가 raw를 삭제 — toktrack만 보유)인지, **missing**(데이터 없음 — 안 쓴 날이거나 toktrack이 보기 전에 사라진 날; 손실로 단정하지 않음)인지 보여줍니다.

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

전체 일별 내역은 `toktrack audit --json`, 또는 TUI에서 **Audit** 탭(`4` 키)으로 시각적 커버리지 맵을 확인하세요.

### Claude Code 자동 삭제 비활성화

```json
// ~/.claude/settings.json
{
  "cleanupPeriodDays": 9999999999
}
```

### 캐시 초기화

```bash
rm -rf ~/.toktrack/cache/
```

다음 실행 시 사용 가능한 세션 데이터로부터 캐시를 재구축합니다.

## 동작 방식

![architecture](assets/architecture.png)

**콜드 경로** (첫 실행): 전체 glob 스캔 → 병렬 SIMD 파싱 → 캐시 구축 → 집계.

**웜 경로** (캐시 있음): 캐시된 요약 로드 → 최근 파일만 파싱 (어제 자정 mtime 필터) → 병합 → 집계.

> **Deep Dive:** [Node.js CLI를 Rust로 재작성 — 43초에서 1초로](https://mag1c.tistory.com/601) | [English](https://medium.com/@diehreo/i-rewrote-a-node-js-cli-in-rust-it-went-from-43s-to-1s-c13e38e7fe88)

## 개발

```bash
make check    # fmt + clippy + test (커밋 전 실행)
cargo test    # 테스트 실행
cargo bench   # 벤치마크 실행
```

## 로드맵

현재 8개 CLI 지원 (Claude Code, Copilot, Codex, Gemini, Qwen Code, OpenCode, PI Agent, Antigravity) — [지원하는 AI CLI](#지원하는-ai-cli) 참조. 예정: 실시간/번레이트 모니터링, MCP 서버 / statusline, 추가 CLI(Goose, Amp, Kimi).

## 기여하기

이슈와 PR 환영합니다!

```bash
make check  # PR 전 실행
```

## Star History

<a href="https://www.star-history.com/#mag123c/toktrack&Date">
 <picture>
   <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=mag123c/toktrack&type=Date&theme=dark" />
   <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=mag123c/toktrack&type=Date" />
   <img alt="Star History Chart" src="https://api.star-history.com/svg?repos=mag123c/toktrack&type=Date" />
 </picture>
</a>

## 라이선스

MIT

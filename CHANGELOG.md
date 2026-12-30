# Changelog

## [2.24.1](https://github.com/mag123c/toktrack/compare/v2.24.0...v2.24.1) (2026-12-29)


### Performance

* **cache:** read only what was added to session logs ([#338](https://github.com/mag123c/toktrack/issues/338)) ([b6269d4](https://github.com/mag123c/toktrack/commit/b6269d470262803db1a5ffe41bb87e80a9646969))
* **parser:** skip log lines without usage ([#336](https://github.com/mag123c/toktrack/issues/336)) ([fbbb2a7](https://github.com/mag123c/toktrack/commit/fbbb2a7420dd8f24aac5a93afa70c6ac97204d97))

## [2.24.0](https://github.com/mag123c/toktrack/compare/v2.23.1...v2.24.0) (2026-12-29)


### Features

* **cli:** mark usage without a price in JSON output ([#335](https://github.com/mag123c/toktrack/issues/335)) ([e8c180d](https://github.com/mag123c/toktrack/commit/e8c180d19561dd62351341f402c537117a69971d))
* **parser:** add omp token tracking ([#331](https://github.com/mag123c/toktrack/issues/331)) ([a42ec90](https://github.com/mag123c/toktrack/commit/a42ec9043891ebb82e018dfc77bf7eb1dcf54e97))

## [2.23.1](https://github.com/mag123c/toktrack/compare/v2.23.0...v2.23.1) (2026-12-27)


### Bug Fixes

* **cache:** keep Codex days whose rollouts were partly deleted ([#324](https://github.com/mag123c/toktrack/issues/324)) ([bef4e0d](https://github.com/mag123c/toktrack/commit/bef4e0d34074d6cd84428564f30e5e8df6d56679))
* **cache:** keep days whose session logs were already deleted ([#317](https://github.com/mag123c/toktrack/issues/317)) ([0dc1564](https://github.com/mag123c/toktrack/commit/0dc1564c7c6ffc633791fde194081bce9f0a53e6))
* **parser:** count model calls that Codex, Pi and Antigravity log outside normal turns ([#318](https://github.com/mag123c/toktrack/issues/318)) ([9b7224e](https://github.com/mag123c/toktrack/commit/9b7224ea163cb3184c1b3e04a91dcc158686732f))
* **parser:** keep the fullest copy of a streamed Claude response ([#320](https://github.com/mag123c/toktrack/issues/320)) ([1acf835](https://github.com/mag123c/toktrack/commit/1acf8359b3529313945c31428586e8bb803241dc))
* **parser:** price Codex tiers and cache writes, and Claude US-only inference ([#330](https://github.com/mag123c/toktrack/issues/330)) ([88b63dc](https://github.com/mag123c/toktrack/commit/88b63dc392a670eac02057e16b9ada11238db21e))
* **parser:** read session logs from the places CLIs now write them ([#326](https://github.com/mag123c/toktrack/issues/326)) ([daa63d0](https://github.com/mag123c/toktrack/commit/daa63d045d065ffce6f1d1c16058b9d0d46b40c3))
* **services:** apply announced price changes from their start date ([#329](https://github.com/mag123c/toktrack/issues/329)) ([74d1a3f](https://github.com/mag123c/toktrack/commit/74d1a3fb6cc69cb07926b4f4873fce0103e4d7f7))
* **services:** bill long prompts, Fast and Qwen by the published rules ([#328](https://github.com/mag123c/toktrack/issues/328)) ([a0d84cc](https://github.com/mag123c/toktrack/commit/a0d84cc7ef840e8c669dd9bb3a21b081708df861))
* **services:** keep prices of retired models and price Qwen, Grok, GLM, Kimi and MiniMax ([#327](https://github.com/mag123c/toktrack/issues/327)) ([525df7b](https://github.com/mag123c/toktrack/commit/525df7bca757436be4cf5b378cedb8ceeec8dd28))
* **services:** price dotted model names with a prefix or suffix ([#321](https://github.com/mag123c/toktrack/issues/321)) ([c995ef5](https://github.com/mag123c/toktrack/commit/c995ef5af8c912cd25e8a32dcb3b73933e3c0bd7))


### Performance

* **services:** scan the price table once per model name ([#325](https://github.com/mag123c/toktrack/issues/325)) ([258ab66](https://github.com/mag123c/toktrack/commit/258ab66e50f54be5e6012813f3beb04102a6fccf))

## [2.23.0](https://github.com/mag123c/toktrack/compare/v2.22.0...v2.23.0) (2026-12-14)


### Features

* **cli:** offer a shareable post after recap video export ([#309](https://github.com/mag123c/toktrack/issues/309)) ([a86af78](https://github.com/mag123c/toktrack/commit/a86af78d6dbb3a4d859e1cdbe61d28efb4e04283))

## [2.22.0](https://github.com/mag123c/toktrack/compare/v2.21.0...v2.22.0) (2026-12-14)


### Features

* **tui:** add a December recap preview to Overview ([#307](https://github.com/mag123c/toktrack/issues/307)) ([443f04f](https://github.com/mag123c/toktrack/commit/443f04ffaa35add54af620786bfdd3251172b9cd))

## [2.21.0](https://github.com/mag123c/toktrack/compare/v2.20.0...v2.21.0) (2026-12-14)


### Features

* **cli:** export an annual AI coding recap as a video ([#305](https://github.com/mag123c/toktrack/issues/305)) ([681a0ca](https://github.com/mag123c/toktrack/commit/681a0ca27a170fe9757b2d80d0bbfdfbe0ed33f7))

## [2.20.0](https://github.com/mag123c/toktrack/compare/v2.19.0...v2.20.0) (2026-12-09)


### Features

* **parser:** discover Antigravity variants and ANTIGRAVITY_GEMINI_DIRS ([#301](https://github.com/mag123c/toktrack/issues/301)) ([927e1a2](https://github.com/mag123c/toktrack/commit/927e1a26e29e769305d689c174c7f7c386f8f813))


### Bug Fixes

* **cache:** recompute the warm path from the previous run's date ([#273](https://github.com/mag123c/toktrack/issues/273)) ([45a34ed](https://github.com/mag123c/toktrack/commit/45a34edbb1d59622e20dd92e80e5fb7cbe88506e))
* **parser:** dedup Codex fork replays across rollout files ([#269](https://github.com/mag123c/toktrack/issues/269)) ([28b4020](https://github.com/mag123c/toktrack/commit/28b4020b2f7aca9ff8bc8db92e2427263329757d))
* **parser:** read Codex rollouts compressed to .jsonl.zst ([#271](https://github.com/mag123c/toktrack/issues/271)) ([b21afbc](https://github.com/mag123c/toktrack/commit/b21afbcbb9613e7b64603f59f74a26709320ef91))

## [2.19.0](https://github.com/mag123c/toktrack/compare/v2.18.0...v2.19.0) (2026-11-29)


### Features

* **parser:** Track Cline token usage ([#280](https://github.com/mag123c/toktrack/issues/280)) ([9cda218](https://github.com/mag123c/toktrack/commit/9cda2189d778cc3ef8ca67b5362dade7513c28bd))


### Bug Fixes

* **parser:** date Antigravity usage correctly on agy 1.5.12+ ([#295](https://github.com/mag123c/toktrack/issues/295)) ([ac1a7ea](https://github.com/mag123c/toktrack/commit/ac1a7eab28fb520b25086b8aa236969a80900dce))
* **parser:** read Antigravity conversations from current IDE directory ([#293](https://github.com/mag123c/toktrack/issues/293)) ([d79160f](https://github.com/mag123c/toktrack/commit/d79160f6bc8b98bc7751d7ca7e5c9d60940cbf62))
* **services:** resolve bare Gemini ids against gemini/ pricing keys ([#294](https://github.com/mag123c/toktrack/issues/294)) ([401a3bc](https://github.com/mag123c/toktrack/commit/401a3bc36c43c577c091c4bc10e44400db5639c7))

## [2.18.0](https://github.com/mag123c/toktrack/compare/v2.17.5...v2.18.0) (2026-11-03)


### Features

* **services:** fold git worktrees into their main repo's starred root ([#285](https://github.com/mag123c/toktrack/issues/285)) ([f65f80a](https://github.com/mag123c/toktrack/commit/f65f80a763b99615ee1f249650aed05da8cba649))
* **tui:** scope the Projects tab to today, this week or this month ([#284](https://github.com/mag123c/toktrack/issues/284)) ([6a81d54](https://github.com/mag123c/toktrack/commit/6a81d54fb1376efe727c83d3b2254458563d43ad))
* **tui:** select overview total to drill into all sources ([#279](https://github.com/mag123c/toktrack/issues/279)) ([f689780](https://github.com/mag123c/toktrack/commit/f689780a4e57a11e5e831e0cdb070c13b0b6b6c7))
* **tui:** star project root folders to fold subfolders ([#278](https://github.com/mag123c/toktrack/issues/278)) ([0f99051](https://github.com/mag123c/toktrack/commit/0f99051def36394898ec264e1fe10279c219bc08))


### Bug Fixes

* **services:** keep config comments on save and use an ASCII root marker ([#283](https://github.com/mag123c/toktrack/issues/283)) ([996ddbe](https://github.com/mag123c/toktrack/commit/996ddbebe2923f2eac4f9a27a927f67b75c3cdc9))

## [2.17.5](https://github.com/mag123c/toktrack/compare/v2.17.4...v2.17.5) (2026-10-20)


### Bug Fixes

* **cache:** recompute a partial latest day when the next run is two days later ([#270](https://github.com/mag123c/toktrack/issues/270)) ([dee83a5](https://github.com/mag123c/toktrack/commit/dee83a55a0ca6283403e1e617040c14f760dc048))
* **parser:** attribute Claude Code usage to the session's launch directory ([#265](https://github.com/mag123c/toktrack/issues/265)) ([249c50b](https://github.com/mag123c/toktrack/commit/249c50ba951739468bb52ddd802631d3becdf236))
* **parser:** fold Claude Code worktree cwds into their repo project ([#264](https://github.com/mag123c/toktrack/issues/264)) ([73132ae](https://github.com/mag123c/toktrack/commit/73132aed7ede736836381bd74860dfc432e36d9b))

## [2.17.4](https://github.com/mag123c/toktrack/compare/v2.17.3...v2.17.4) (2026-09-22)


### Bug Fixes

* **parser:** count OpenCode v2 compaction usage and stream SQLite rows ([#261](https://github.com/mag123c/toktrack/issues/261)) ([8c69120](https://github.com/mag123c/toktrack/commit/8c6912043a857a784c5ee4ccfc7dbcaf85899113))
* **parser:** track OpenCode v2 usage without migration duplicates ([#259](https://github.com/mag123c/toktrack/issues/259)) ([b4b6836](https://github.com/mag123c/toktrack/commit/b4b6836530bbaf96bd63916aa9cf15d0670ed061))

## [2.17.3](https://github.com/mag123c/toktrack/compare/v2.17.2...v2.17.3) (2026-09-21)


### Bug Fixes

* **ci:** stop denying linker warnings in release builds ([#256](https://github.com/mag123c/toktrack/issues/256)) ([8a50f27](https://github.com/mag123c/toktrack/commit/8a50f27426d371a2c5f164a6e561b6edb9a54ab2))
* **parser:** collapse byte-identical token_count re-emissions (key on total+last) ([#250](https://github.com/mag123c/toktrack/issues/250)) ([a85022d](https://github.com/mag123c/toktrack/commit/a85022db88c58d85891e00e87f918d1d24e2f669))

## [2.17.2](https://github.com/mag123c/toktrack/compare/v2.17.1...v2.17.2) (2026-09-20)


### Bug Fixes

* **parser:** account for recorded Codex Fast pricing ([#255](https://github.com/mag123c/toktrack/issues/255)) ([7d3fefd](https://github.com/mag123c/toktrack/commit/7d3fefd6e215a5fff1c2f78fe89e0e6e13d626de))
* **parser:** escape data directory paths when collecting files ([#254](https://github.com/mag123c/toktrack/issues/254)) ([98c6a19](https://github.com/mag123c/toktrack/commit/98c6a19e56154c74a7cf9b4c681057c5bc89669c))
* **parser:** include archived Codex sessions ([#251](https://github.com/mag123c/toktrack/issues/251)) ([45ff79e](https://github.com/mag123c/toktrack/commit/45ff79e5912c6f2484103007973e074ac92a8556))
* **services:** key the Codex Fast table on normalized model names ([31efb46](https://github.com/mag123c/toktrack/commit/31efb46bf2fca40c92c55a4edfe9f2a188491cdb))
* **services:** sync remote Codex archived sessions ([#253](https://github.com/mag123c/toktrack/issues/253)) ([9e0726a](https://github.com/mag123c/toktrack/commit/9e0726af211677708e0ecc9824b79d54074a9b23))

## [2.17.1](https://github.com/mag123c/toktrack/compare/v2.17.0...v2.17.1) (2026-09-04)


### Bug Fixes

* **tui:** keep four source rows on short terminals ([#245](https://github.com/mag123c/toktrack/issues/245)) ([2f3f66d](https://github.com/mag123c/toktrack/commit/2f3f66db361bf15dde85cc581e1b7baced86e8e0))
* **tui:** make overview sources list scrollable ([#242](https://github.com/mag123c/toktrack/issues/242)) ([c5dd07e](https://github.com/mag123c/toktrack/commit/c5dd07e9bd99eba5cd94d0be71eb30717396751c))

## [2.17.0](https://github.com/mag123c/toktrack/compare/v2.16.1...v2.17.0) (2026-08-29)


### Features

* **parser:** add Grok CLI token tracking ([#235](https://github.com/mag123c/toktrack/issues/235)) ([f5e0227](https://github.com/mag123c/toktrack/commit/f5e022747ad3f6cc79796a6d5a87ab97894c6053))


### Bug Fixes

* **parser:** keep Grok cost and dropped turns honest ([#237](https://github.com/mag123c/toktrack/issues/237)) ([723432a](https://github.com/mag123c/toktrack/commit/723432aeee78651a89e170d6b7f34d465b614a53))

## [2.16.1](https://github.com/mag123c/toktrack/compare/v2.16.0...v2.16.1) (2026-08-18)


### Bug Fixes

* **services:** correct cache and fast-mode pricing ([#232](https://github.com/mag123c/toktrack/issues/232)) ([3d3ecfc](https://github.com/mag123c/toktrack/commit/3d3ecfc5513ece83041b5a6e2ed0b61989678482))

## [2.16.0](https://github.com/mag123c/toktrack/compare/v2.15.0...v2.16.0) (2026-07-17)


### Features

* **main:** Add copilot usage tracking ([#211](https://github.com/mag123c/toktrack/issues/211)) ([6916b77](https://github.com/mag123c/toktrack/commit/6916b771591b453582f647ebb3e680131872ace1))


### Bug Fixes

* **parser:** Resolve gemini-default by timestamp ([#209](https://github.com/mag123c/toktrack/issues/209)) ([89a4de0](https://github.com/mag123c/toktrack/commit/89a4de047f40ea8a9ab2d2e2d5fd4696d9792cc9))
* **parser:** stop silent token loss and stale cache in copilot sessions ([#213](https://github.com/mag123c/toktrack/issues/213)) ([e7c1753](https://github.com/mag123c/toktrack/commit/e7c17539f24054ba5d3397da88512cb1b248383d))


### Refactoring

* **cli:** remove redundant comments ([#214](https://github.com/mag123c/toktrack/issues/214)) ([62864b6](https://github.com/mag123c/toktrack/commit/62864b6859ff8588f7efcfa81fc40927b7a96f4a))
* **parser:** dedupe gemini-default resolver, pin boundaries ([efc2f34](https://github.com/mag123c/toktrack/commit/efc2f34f4e26d3795e5323dc9d9f0692f5a86bce))

## [2.15.0](https://github.com/mag123c/toktrack/compare/v2.14.1...v2.15.0) (2026-07-08)


### Features

* **tui:** add sort key/direction toggle (date/cost/tokens) to daily tables ([#207](https://github.com/mag123c/toktrack/issues/207)) ([558efc3](https://github.com/mag123c/toktrack/commit/558efc30e9cd69e0804feaf0435878853fc2249a))

## [2.14.1](https://github.com/mag123c/toktrack/compare/v2.14.0...v2.14.1) (2026-07-03)


### Bug Fixes

* **cli:** Add explicit version to homebrew formula ([#203](https://github.com/mag123c/toktrack/issues/203)) ([7acdd1f](https://github.com/mag123c/toktrack/commit/7acdd1f81ade01013945816409be36f8cee04266))

## [2.14.0](https://github.com/mag123c/toktrack/compare/v2.13.1...v2.14.0) (2026-07-02)


### Features

* **tui:** add manual refresh with 'r' key ([#198](https://github.com/mag123c/toktrack/issues/198)) ([#199](https://github.com/mag123c/toktrack/issues/199)) ([3d806f6](https://github.com/mag123c/toktrack/commit/3d806f6d8a4a5fd78918c00614371456c84b0e08))

## [2.13.1](https://github.com/mag123c/toktrack/compare/v2.13.0...v2.13.1) (2026-06-27)


### Bug Fixes

* **parser:** close unresolved review nits from recently merged PRs ([#194](https://github.com/mag123c/toktrack/issues/194)) ([d9e65c0](https://github.com/mag123c/toktrack/commit/d9e65c0eabf024c9b4f5b891fe319b1f77e325af))

## [2.13.0](https://github.com/mag123c/toktrack/compare/v2.12.0...v2.13.0) (2026-06-26)


### Features

* **parser:** add Antigravity IDE/CLI token tracking ([#192](https://github.com/mag123c/toktrack/issues/192)) ([f5ac9bf](https://github.com/mag123c/toktrack/commit/f5ac9bfef042b085e92bcb4ea67d4a694dbc3bdf))

## [2.12.0](https://github.com/mag123c/toktrack/compare/v2.11.0...v2.12.0) (2026-06-21)


### Features

* **parser:** support Qwen Code &gt;=0.18 projects log format ([#187](https://github.com/mag123c/toktrack/issues/187)) ([19221fd](https://github.com/mag123c/toktrack/commit/19221fd8411f89cc4549c8746c538de4fd84b4fd))


### Bug Fixes

* **tui:** render nav bar on the top row across all views ([#188](https://github.com/mag123c/toktrack/issues/188)) ([1cc9823](https://github.com/mag123c/toktrack/commit/1cc982397dddb58ad588c4fd671ad8e9b2ac8523))

## [2.11.0](https://github.com/mag123c/toktrack/compare/v2.10.0...v2.11.0) (2026-06-20)


### Features

* **tui:** add Projects tab with per-project token breakdown ([#185](https://github.com/mag123c/toktrack/issues/185)) ([f8316b7](https://github.com/mag123c/toktrack/commit/f8316b76b09cd258490411f783f748dd1cb10b67))

## [2.10.0](https://github.com/mag123c/toktrack/compare/v2.9.0...v2.10.0) (2026-06-08)


### Features

* data-preservation audit (CLI + TUI) ([#178](https://github.com/mag123c/toktrack/issues/178)) ([a2794d9](https://github.com/mag123c/toktrack/commit/a2794d9c7c62178af96d0c823985ed5aefd1fc45))

## [2.9.0](https://github.com/mag123c/toktrack/compare/v2.8.1...v2.9.0) (2026-06-06)


### Features

* Add support for tracking codex usage from SSH remote environments. ([#156](https://github.com/mag123c/toktrack/issues/156)) ([6d0cdd7](https://github.com/mag123c/toktrack/commit/6d0cdd7df12cfdca7a9b5e1da3f58605f0c66762))

## [2.8.1](https://github.com/mag123c/toktrack/compare/v2.8.0...v2.8.1) (2026-06-04)


### Bug Fixes

* **services:** Stop antigravity notice from bleeding over the TUI ([#174](https://github.com/mag123c/toktrack/issues/174)) ([d857c7f](https://github.com/mag123c/toktrack/commit/d857c7f6a839e32912186e2b1e3372536cbf88ae))

## [2.8.0](https://github.com/mag123c/toktrack/compare/v2.7.4...v2.8.0) (2026-06-01)


### Features

* capture Claude web_fetch_requests with optional custom pricing ([4b36d21](https://github.com/mag123c/toktrack/commit/4b36d21a6750aa5027f9a6a40f58fc5742a97fdb))
* **parser:** add Qwen Code support (Gemini-format fork) ([ac39686](https://github.com/mag123c/toktrack/commit/ac39686c8c5f14dd3079f356831c0b7a235b8caa))
* **parser:** common data-dir discovery with env-var overrides ([3a119ed](https://github.com/mag123c/toktrack/commit/3a119ed53156efa23000663ee0604fe78397fe73))
* **services:** detect and surface unsupported Antigravity CLI ([1572470](https://github.com/mag123c/toktrack/commit/1572470d2ffa644b3a6e0ecfcb56dc2299f1c7b5))
* **services:** generalize tiered pricing to 128k/256k/272k breakpoints ([9dd247b](https://github.com/mag123c/toktrack/commit/9dd247bfb4eefab3fc5b176d2ff2ab8d23e44b66))
* **services:** label estimated (LiteLLM-calculated) source costs ([3bbef87](https://github.com/mag123c/toktrack/commit/3bbef87d8cf35c3dd701b2eae14a94a3172e853b))
* **services:** vendored pricing snapshot as offline fallback ([f0026e9](https://github.com/mag123c/toktrack/commit/f0026e9da6b5246b8625e165da1040ccdad4dadf))
* **types:** token semantics v2 (reasoning rename, reported total, Gemini cached fix) ([9876a72](https://github.com/mag123c/toktrack/commit/9876a725d4779fa8c68b4e46875efec1e2e87cb0))


### Bug Fixes

* address 2.8.0 review findings ([2fbee2e](https://github.com/mag123c/toktrack/commit/2fbee2ebbdd8c133eefacb7de584e8172d2dcc34))
* **services:** correct web search and reasoning token cost ([8c7ed0d](https://github.com/mag123c/toktrack/commit/8c7ed0d4eeb47e67f9b1420bd26b395ab3aeb8e5))

## [2.7.4](https://github.com/mag123c/toktrack/compare/v2.7.3...v2.7.4) (2026-05-14)


### Bug Fixes

* **ci:** rewrite homebrew bump with explicit URL + sha256 ([#152](https://github.com/mag123c/toktrack/issues/152)) ([b70206f](https://github.com/mag123c/toktrack/commit/b70206f05b86ee34cf3ade9a94f07a50a1e9bf09))

## [2.7.3](https://github.com/mag123c/toktrack/compare/v2.7.2...v2.7.3) (2026-05-14)


### Bug Fixes

* **ci:** switch release.yml to actions-rust-lang/setup-rust-toolchain ([#150](https://github.com/mag123c/toktrack/issues/150)) ([30fe3cf](https://github.com/mag123c/toktrack/commit/30fe3cf7400edd085b09cbff6381a4d942b5715e))

## [2.7.2](https://github.com/mag123c/toktrack/compare/v2.7.1...v2.7.2) (2026-05-14)


### Bug Fixes

* **parser:** merge gemini env-var tests to avoid cargo-parallel race ([#148](https://github.com/mag123c/toktrack/issues/148)) ([317ddec](https://github.com/mag123c/toktrack/commit/317ddec531428edba9ada97d52c4c30a183cdb65))

## [2.7.1](https://github.com/mag123c/toktrack/compare/v2.7.0...v2.7.1) (2026-05-14)


### Bug Fixes

* **ci:** pin dtolnay/rust-toolchain to [@stable](https://github.com/stable) ref ([#146](https://github.com/mag123c/toktrack/issues/146)) ([a8f0ec9](https://github.com/mag123c/toktrack/commit/a8f0ec9a09c9ad1baef5e3f6f2e193e9ff1ef8d3))
* **parser:** support gemini-cli JSONL format ([#144](https://github.com/mag123c/toktrack/issues/144)) ([#145](https://github.com/mag123c/toktrack/issues/145)) ([7ea890a](https://github.com/mag123c/toktrack/commit/7ea890a6bd6d4e37eda1cb1614edf069035884cd))

## [2.7.0](https://github.com/mag123c/toktrack/compare/v2.6.0...v2.7.0) (2026-05-02)


### Features

* **parser:** add SQLite reader for OpenCode v1.2.0+ ([#138](https://github.com/mag123c/toktrack/issues/138)) ([#139](https://github.com/mag123c/toktrack/issues/139)) ([b47e588](https://github.com/mag123c/toktrack/commit/b47e5885522939769ca3935ba001b77a328fdd3a))

## [2.6.0](https://github.com/mag123c/toktrack/compare/v2.5.0...v2.6.0) (2026-04-27)


### Features

* **services:** expose provider info in JSON model breakdown ([#134](https://github.com/mag123c/toktrack/issues/134)) ([#135](https://github.com/mag123c/toktrack/issues/135)) ([a82e4b3](https://github.com/mag123c/toktrack/commit/a82e4b3e0ebcfc50e30eb6a5b7013993b130609a))

## [2.5.0](https://github.com/mag123c/toktrack/compare/v2.4.1...v2.5.0) (2026-04-19)


### Features

* **ci:** add Homebrew tap support ([#123](https://github.com/mag123c/toktrack/issues/123)) ([#125](https://github.com/mag123c/toktrack/issues/125)) ([a4b29e3](https://github.com/mag123c/toktrack/commit/a4b29e352bc4fab86087c2668b6f059f16e5e31a))

## [2.4.1](https://github.com/mag123c/toktrack/compare/v2.4.0...v2.4.1) (2026-04-18)


### Bug Fixes

* **clippy:** resolve lints introduced in rust 1.95 ([#126](https://github.com/mag123c/toktrack/issues/126)) ([0ff2d84](https://github.com/mag123c/toktrack/commit/0ff2d8488d059e8ed131716baed85573fe894f64))

## [2.4.0](https://github.com/mag123c/toktrack/compare/v2.3.2...v2.4.0) (2026-04-08)


### Features

* **parser:** add PI Agent usage parser support ([7390cdf](https://github.com/mag123c/toktrack/commit/7390cdfaa90d7a71aa2201711f79ab727ea0337e))
* **parser:** add PI Agent usage parser support ([b1ebb9f](https://github.com/mag123c/toktrack/commit/b1ebb9f524bac47ff1e885b6f7ab2783ee91d266))


### Refactoring

* **parser:** drop pi-agent model_change inheritance dead code ([1e7faa1](https://github.com/mag123c/toktrack/commit/1e7faa119aa3a3c1215949b94246d9a9e39a9b75))

## [2.3.2](https://github.com/mag123c/toktrack/compare/v2.3.1...v2.3.2) (2026-04-04)


### Refactoring

* replace production unwrap with expect + add source_detail tests ([3deec5f](https://github.com/mag123c/toktrack/commit/3deec5f90226125d2df92874af5ab3c4c9a0c120))
* **report,services:** replace unwrap with expect and idiomatic match ([fee9bd3](https://github.com/mag123c/toktrack/commit/fee9bd31aaa8d63ed8ea9af6a3663e2214954216))

## [2.3.1](https://github.com/mag123c/toktrack/compare/v2.3.0...v2.3.1) (2026-04-04)


### Bug Fixes

* **ci:** replace --auto merge with direct merge in release-please ([f1dd7aa](https://github.com/mag123c/toktrack/commit/f1dd7aa718c8a90874494bad80ff1971438ed5a4))

## [2.3.0](https://github.com/mag123c/toktrack/compare/v2.2.0...v2.3.0) (2026-04-04)


### Features

* **services:** add TOKTRACK_PRICING_FILE env var and tiered pricing in custom config ([b3b93b2](https://github.com/mag123c/toktrack/commit/b3b93b21dd7c9aa69d40f189f534e55f7a80e3fc)), closes [#110](https://github.com/mag123c/toktrack/issues/110)
* **services:** TOKTRACK_PRICING_FILE env var + tiered custom pricing ([81f91ee](https://github.com/mag123c/toktrack/commit/81f91ee3fc7b364fa296e25a9155e58156702def))

## [2.2.0](https://github.com/mag123c/toktrack/compare/v2.1.2...v2.2.0) (2026-04-03)


### Features

* custom pricing, cache TTL tiers, web_search cost ([e754701](https://github.com/mag123c/toktrack/commit/e75470103fb6f40891c39685e6a842cb61017df6))
* **services:** custom pricing, cache TTL tiers, web_search cost ([3b94e1d](https://github.com/mag123c/toktrack/commit/3b94e1da5094c9f3015ed6dbf82c1bf03ba83aa7)), closes [#110](https://github.com/mag123c/toktrack/issues/110)

## [2.1.2](https://github.com/mag123c/toktrack/compare/v2.1.1...v2.1.2) (2026-03-18)


### Bug Fixes

* **cli:** prevent box drawing overflow with dynamic line padding ([587e59d](https://github.com/mag123c/toktrack/commit/587e59deb435a550566a5c6ecf4b7896d193e681))

## [2.1.1](https://github.com/mag123c/toktrack/compare/v2.1.0...v2.1.1) (2026-03-18)


### Bug Fixes

* **cli:** filter source usage by report period ([7c605d2](https://github.com/mag123c/toktrack/commit/7c605d212adfa32a372e66214ae022de68f3391a))

## [2.1.0](https://github.com/mag123c/toktrack/compare/v2.0.0...v2.1.0) (2026-03-18)


### Features

* **cli:** add report subcommand for usage receipt generation ([#106](https://github.com/mag123c/toktrack/issues/106)) ([e620e28](https://github.com/mag123c/toktrack/commit/e620e283a69264cfee7985e77804dea9b3714a3a))

## [2.0.0](https://github.com/mag123c/toktrack/compare/v1.2.1...v2.0.0) (2026-03-17)


### ⚠ BREAKING CHANGES

* first stable release

### Features

* add workflow skills and hooks ([5942686](https://github.com/mag123c/toktrack/commit/59426864d69604056eab4134025f2d306cbad4ed))
* **cache:** add version-based cache invalidation ([e6b4310](https://github.com/mag123c/toktrack/commit/e6b43103ffcbada35f69091a557cbce791932d3b))
* **ci:** add Linux musl build targets ([6c1bacf](https://github.com/mag123c/toktrack/commit/6c1bacf33c6ffb9676a5e8054e7e856f553c1885))
* **ci:** add Linux musl build targets for RHEL/Alpine compatibility ([60b94ba](https://github.com/mag123c/toktrack/commit/60b94bac67b33b8e7fda0bb0ff7ce15d06a3e37d))
* **cli:** add weekly/monthly subcommands, TUI-first dispatch ([5a6ef44](https://github.com/mag123c/toktrack/commit/5a6ef44df5d249eb4425de854f5ba202fc14698c))
* **parser:** add CLIParser trait and ClaudeCodeParser ([b0ea9a6](https://github.com/mag123c/toktrack/commit/b0ea9a697c8d5b6f41daa30e99df449340da829e))
* **parser:** add multi-CLI support (Codex + Gemini) ([#12](https://github.com/mag123c/toktrack/issues/12)) ([dae499e](https://github.com/mag123c/toktrack/commit/dae499e04da775791d3a34d6a5678f7a35c34633))
* **parser:** add OpenCode CLI support ([cd503da](https://github.com/mag123c/toktrack/commit/cd503da77623fa9e57b9c512c661131a47007e18))
* **parser:** CLIParser trait and ClaudeCodeParser implementation ([ecaad8b](https://github.com/mag123c/toktrack/commit/ecaad8b020f0517636856e4213099a269cd69ee1))
* release v1.0.0 with updated demo ([8c383ae](https://github.com/mag123c/toktrack/commit/8c383aeb363494a3c07af9e85d89d0050a03b3ea))
* **services:** add model normalizer and source usage aggregation ([ad1eab8](https://github.com/mag123c/toktrack/commit/ad1eab814a238e39f69aae9beff55a511c277dae))
* **services:** add npm update checker for TUI startup ([247a8d7](https://github.com/mag123c/toktrack/commit/247a8d74d3157761bc96f78acf035689607bc7d4))
* **services:** add tiered pricing support for above-200k tokens ([cc4e222](https://github.com/mag123c/toktrack/commit/cc4e22257bb0a9e0294b9a809543eee51468ca26))
* **skills:** add /next skill for session start ([1bf5b25](https://github.com/mag123c/toktrack/commit/1bf5b25599a89885ee4badcc126579caf7a0ef82))
* **tui:** add dim overlay for update popups ([dfa13ba](https://github.com/mag123c/toktrack/commit/dfa13babc1d88f8a8a37b4116013213e8b5095d2))
* **tui:** add display_name() for human-readable model names ([7b21c19](https://github.com/mag123c/toktrack/commit/7b21c19e24386d5fddad36e4cbe04f18441586e4))
* **tui:** add model breakdown popup for Daily tab ([6b8ac4a](https://github.com/mag123c/toktrack/commit/6b8ac4ac2cb7015faf059c40bdcc62fd9ca750a3))
* **tui:** add quit confirmation popup ([21a0f12](https://github.com/mag123c/toktrack/commit/21a0f12b6377fd4b0e0a80207b604038ad17627a))
* **tui:** add source detail drill-down view ([aebd0bc](https://github.com/mag123c/toktrack/commit/aebd0bc15e1dc7fe3575d9216b4fbf4e0a955222))
* **tui:** add theme auto-detection and responsive daily columns ([d2c162a](https://github.com/mag123c/toktrack/commit/d2c162a72c75bc5a6a0fe029c7becd1e6cbe4f48))
* **tui:** add weekly/monthly view modes to Daily tab ([45eab98](https://github.com/mag123c/toktrack/commit/45eab98a5dd5cd7c2d9b7802bcfb7a2fbabe201a))
* **tui:** complete TUI implementation with CLI commands and npm wrapper ([#11](https://github.com/mag123c/toktrack/issues/11)) ([09ff79c](https://github.com/mag123c/toktrack/commit/09ff79c6b1aaeba3950025690b6f529a9a17df2d))
* **tui:** display version in loading screen and help popup ([af33c6a](https://github.com/mag123c/toktrack/commit/af33c6a9ca0341fe574c4fdfb5706e0cc8854fbc))
* **tui:** improve spike colors, tab order, and daily view UX ([0b01efa](https://github.com/mag123c/toktrack/commit/0b01efa96b94974feebbae7fb84b19b1d8ab59ff))
* **tui:** improve UI responsiveness and alignment ([53f838f](https://github.com/mag123c/toktrack/commit/53f838fe45171cb376ce69d01ffd02cd91050274))
* **tui:** move update notification to in-TUI overlay popup ([f646a55](https://github.com/mag123c/toktrack/commit/f646a5576b666d936e2680cea791b86eda88ae88))
* **tui:** replace update popup key hints with arrow-select UI ([48ab39c](https://github.com/mag123c/toktrack/commit/48ab39c19642294f69383baa1defd750cfb07765))
* **tui:** visual spike detection in daily view cost column ([75cf377](https://github.com/mag123c/toktrack/commit/75cf377f38aa5faeeac96e4abd60e4c5fd8511f9)), closes [#46](https://github.com/mag123c/toktrack/issues/46)


### Bug Fixes

* **cache:** bump CACHE_VERSION to 6 for cost calculation changes ([b4daaf7](https://github.com/mag123c/toktrack/commit/b4daaf71606921b73b1554c6b8d055fa490d4ede))
* **cache:** preserve historical data on version mismatch ([c4420e0](https://github.com/mag123c/toktrack/commit/c4420e0bef9bf495039ef1666df74a4fec5149c7))
* **cache:** use date boundary instead of sliding window for warm path ([4ad3fde](https://github.com/mag123c/toktrack/commit/4ad3fde16b6f636c7037baf9ff8500e3afd9d6a9))
* **cache:** use separate .lock file for cross-process synchronization ([235ac38](https://github.com/mag123c/toktrack/commit/235ac38a1533d75b57650714189e1b6c33ec1d01))
* **ci:** add workflow_dispatch trigger to release workflow ([8429f69](https://github.com/mag123c/toktrack/commit/8429f69b79d39204f7ef0370f9bb5bb63e132455))
* **ci:** extract PR number from release-please JSON output ([ac3d6c7](https://github.com/mag123c/toktrack/commit/ac3d6c7a78d3faf8299b867aa0bc50ecbc3b5095))
* **ci:** handle GITHUB_TOKEN merge not triggering new workflows ([46a1a82](https://github.com/mag123c/toktrack/commit/46a1a82cd395a5541e961ac70bce4c73fb8f1943))
* **ci:** prefer post-merge tag in release outputs and remove crates.io badge ([b25e303](https://github.com/mag123c/toktrack/commit/b25e303da3f7cd058d09774852d92e2676a1968e))
* **ci:** replace cross run smoke test with file verification ([b316094](https://github.com/mag123c/toktrack/commit/b316094785d4bed52affcc67928767319685c436))
* **ci:** support manual release build for specific tags ([eae4972](https://github.com/mag123c/toktrack/commit/eae4972fb01e319b2b0056c4379647bd4b0bd64f))
* **ci:** trigger release workflow from release-please and fix cross build ([81f88b2](https://github.com/mag123c/toktrack/commit/81f88b2d1df779668be140c1708af91597ccf173))
* **ci:** trigger release workflow on GitHub release events ([cc5a8c3](https://github.com/mag123c/toktrack/commit/cc5a8c3ffe8ccd45065d42340dd9780972c39c97))
* **ci:** use workflow_call instead of workflow_dispatch for release chain ([6d36aa1](https://github.com/mag123c/toktrack/commit/6d36aa1f67ef1cc385d99fd6b92081a00eedcdab))
* **cli:** add DRAFT/PLAN steps to clarify shallow path and fix plan_file location ([f0786bb](https://github.com/mag123c/toktrack/commit/f0786bb546c5fa68cc74be60e70efe6fb2abb074))
* **deps:** use rustls-tls for cross-compile compatibility ([1213118](https://github.com/mag123c/toktrack/commit/1213118dc738148a3e9bd6d936d90c9a406239a0))
* **docs:** add CONTRIBUTING.md and update demo gif ([3b2b31d](https://github.com/mag123c/toktrack/commit/3b2b31d1f758c29a996dbc436ab03fc78db02237))
* **docs:** correct performance stack description (simd-json + rayon, not ratatui) ([dd80b13](https://github.com/mag123c/toktrack/commit/dd80b13e1d3ef2e0f90bdd5f6b10cf78b7ecf12a))
* **docs:** improve README with 1000x performance highlight and data preservation warning ([b2c81b5](https://github.com/mag123c/toktrack/commit/b2c81b587feeb24b65ece15a54bd76138c41c592))
* **docs:** trigger release for readme updates ([25840e8](https://github.com/mag123c/toktrack/commit/25840e82a92091924c3eae62dcedfd9aa35475d9))
* **parser,services:** codex delta parsing, input normalization, fuzzy pricing ([19ff354](https://github.com/mag123c/toktrack/commit/19ff354ea224245c007bf09d7bf2e7a4f1954db0))
* **parser:** improve SAFETY comments, home dir warnings, and UI comment ([7f7fc98](https://github.com/mag123c/toktrack/commit/7f7fc983505c3b2a93141dabb661e36d39e44afa))
* **parser:** restore ParserRegistry in TUI and filter synthetic models ([aa6abc3](https://github.com/mag123c/toktrack/commit/aa6abc328638d1adca84e16de8bc971dcda7ac1f))
* **parser:** skip entries with invalid timestamps instead of using Utc::now() ([89a6999](https://github.com/mag123c/toktrack/commit/89a6999c9aaa2b3c1d449bd1d4f3753cf8e5c1fe))
* **parser:** use last cumulative total_token_usage for Codex sessions ([db3b1ca](https://github.com/mag123c/toktrack/commit/db3b1cabf587bd994f2eadbf19f93e5f7bf6459a))
* **parser:** use message-level model in Gemini parser ([d58d119](https://github.com/mag123c/toktrack/commit/d58d11946d07b71a3c3f43f7770b869873f69e5e))
* **parser:** use Unix timestamp for OpenCode time.created ([4d0e28f](https://github.com/mag123c/toktrack/commit/4d0e28fb8696455ea01c89c2bef022d25520186e))
* **parser:** use XDG standard path for OpenCode data directory ([9f48c99](https://github.com/mag123c/toktrack/commit/9f48c993837faaf84b4c7fd8f814173ec3de3232))
* **services:** check cache version before warm path entry ([ba7d862](https://github.com/mag123c/toktrack/commit/ba7d8624245117151558b5564d7b039ca84422cb))
* **services:** detect warm path date gaps to prevent data loss ([d4806db](https://github.com/mag123c/toktrack/commit/d4806dbd5e9c1ae16b9dd74c92682ee2fdc6c1bf))
* **services:** DST-safe midnight calculation in warm_path_since() ([a31d913](https://github.com/mag123c/toktrack/commit/a31d91313f9c933f6878ad14110f0d39443f3713))
* **services:** fallback to cold path on version mismatch ([b5a59bb](https://github.com/mag123c/toktrack/commit/b5a59bb660b67f16582ef24cd2096568bd7f548b))
* **services:** filter warm path entries to prevent cross-day cache corruption ([5d2f6ce](https://github.com/mag123c/toktrack/commit/5d2f6ce5a19cfe042604586d5a6f43aafa15c1e0))
* **services:** recalculate cost when JSONL costUSD is zero ([edca8b4](https://github.com/mag123c/toktrack/commit/edca8b4bec87a82d8d94b1fecd96e060ea7c174d))
* **services:** refresh expired pricing cache on startup ([7d25147](https://github.com/mag123c/toktrack/commit/7d25147ee675bc920d515c46aa8e261007aa69ac))
* **services:** remove input_tokens double-deduction in cost calculation ([637f939](https://github.com/mag123c/toktrack/commit/637f939d01015d12d1e612b3512380589e92244c))
* **services:** trust Some(0.0) cost instead of recalculating ([9c75257](https://github.com/mag123c/toktrack/commit/9c75257a94ef90f9ebf3ef489e9a2a868903b219))
* **services:** use local timezone for daily usage grouping ([ccd35d4](https://github.com/mag123c/toktrack/commit/ccd35d4663753d80fc0b75d8d9a08036e4a00c65))
* **tui:** color-separate model count - primary=accent, count=muted ([5354a12](https://github.com/mag123c/toktrack/commit/5354a12ad93fc5126e4212ab37af5ed75a9a992c))
* **tui:** filter zero-token models in breakdown popup and daily list ([fb56e3c](https://github.com/mag123c/toktrack/commit/fb56e3cf75f0e799872b033a94d4b49bdddd3f8f))
* **tui:** improve update popup readability and model name parsing ([feee66e](https://github.com/mag123c/toktrack/commit/feee66e6d447ee58bd3a4ac7172b6aaa48a63a24))
* **tui:** QA feedback - footer keys, help, quit colors, cache migration ([8adf0cd](https://github.com/mag123c/toktrack/commit/8adf0cd0cb9b72eaae319222c05054f2130763ce))
* **tui:** QA Round 2 - quit popup, daily columns, model display ([2ecee53](https://github.com/mag123c/toktrack/commit/2ecee532eafa431e3dd3065d1c387b589c7947f4))
* **tui:** remove q/Esc quit triggers, use Ctrl+C only ([0a24603](https://github.com/mag123c/toktrack/commit/0a246030338081344bdc15c50d301f515355fea0))
* **tui:** reverse daily view sort order and initial scroll position ([cd137db](https://github.com/mag123c/toktrack/commit/cd137dbe53ead5e5fa6f82981d0ed2b32f155e47))
* **tui:** update popup styling - LightGreen selection, two-line hints ([85a175b](https://github.com/mag123c/toktrack/commit/85a175bf2efab097ccd041fcab871c8f524f9323))
* **tui:** use ANSI 256 colors and center-align heatmap ([98fc984](https://github.com/mag123c/toktrack/commit/98fc984dd6320eb866d3290d3c60d74bee15f950))
* **tui:** use Fill constraint for heatmap to prevent source bars clipping ([0e9e269](https://github.com/mag123c/toktrack/commit/0e9e26989dd39b9435d07ff3a8b03af83f735c6a))


### Performance

* **parser:** parser benchmark and optimization ([#10](https://github.com/mag123c/toktrack/issues/10)) ([c1fe0e9](https://github.com/mag123c/toktrack/commit/c1fe0e962f856dce5b359f5b5e5a3bf26bd30f18))
* **services:** cache-first loading pipeline for TUI and CLI ([04cd85e](https://github.com/mag123c/toktrack/commit/04cd85ea09a963ee5287dbafbf10df883936399a))


### Refactoring

* **assets:** replace logo with pixel-style SVG ([f8addcd](https://github.com/mag123c/toktrack/commit/f8addcdf3fb29f67a7148ec86ab6986040f22ee4))
* multi-LLM code review fixes ([#59](https://github.com/mag123c/toktrack/issues/59)) ([799b6df](https://github.com/mag123c/toktrack/commit/799b6dfd2dd21ea1eeaaa6d3e074fc5a4c25f958))
* **services:** add DataLoaderService to consolidate data loading ([9d42fa3](https://github.com/mag123c/toktrack/commit/9d42fa31cfd5829de310be4943740eb69bac9624))
* **tui:** 3-tab split with overview cleanup ([f0fa8b5](https://github.com/mag123c/toktrack/commit/f0fa8b54a9ff28bcf9027d78026935eed05b8e24))
* **tui:** dynamic visible rows and simplified source detail ([3c1f5ca](https://github.com/mag123c/toktrack/commit/3c1f5ca9412d363324dff92eb6ce28b4a938f6a8))

## [1.2.1](https://github.com/mag123c/toktrack/compare/v1.2.0...v1.2.1) (2026-03-16)


### Bug Fixes

* **ci:** replace cross run smoke test with file verification ([b316094](https://github.com/mag123c/toktrack/commit/b316094785d4bed52affcc67928767319685c436))

## [1.2.0](https://github.com/mag123c/toktrack/compare/v1.1.2...v1.2.0) (2026-03-13)


### Features

* **ci:** add Linux musl build targets ([6c1bacf](https://github.com/mag123c/toktrack/commit/6c1bacf33c6ffb9676a5e8054e7e856f553c1885))
* **ci:** add Linux musl build targets for RHEL/Alpine compatibility ([60b94ba](https://github.com/mag123c/toktrack/commit/60b94bac67b33b8e7fda0bb0ff7ce15d06a3e37d))

## [1.1.2](https://github.com/mag123c/toktrack/compare/v1.1.1...v1.1.2) (2026-03-03)


### Bug Fixes

* **services:** detect warm path date gaps to prevent data loss ([d4806db](https://github.com/mag123c/toktrack/commit/d4806dbd5e9c1ae16b9dd74c92682ee2fdc6c1bf))

## [1.1.1](https://github.com/mag123c/toktrack/compare/v1.1.0...v1.1.1) (2026-02-27)


### Bug Fixes

* **services:** filter warm path entries to prevent cross-day cache corruption ([5d2f6ce](https://github.com/mag123c/toktrack/commit/5d2f6ce5a19cfe042604586d5a6f43aafa15c1e0))

## [1.1.0](https://github.com/mag123c/toktrack/compare/v1.0.5...v1.1.0) (2026-02-25)


### Features

* **services:** add tiered pricing support for above-200k tokens ([cc4e222](https://github.com/mag123c/toktrack/commit/cc4e22257bb0a9e0294b9a809543eee51468ca26))

## [1.0.5](https://github.com/mag123c/toktrack/compare/v1.0.4...v1.0.5) (2026-02-25)


### Bug Fixes

* **docs:** add CONTRIBUTING.md and update demo gif ([3b2b31d](https://github.com/mag123c/toktrack/commit/3b2b31d1f758c29a996dbc436ab03fc78db02237))

## [1.0.4](https://github.com/mag123c/toktrack/compare/v1.0.3...v1.0.4) (2026-02-09)


### Bug Fixes

* **parser,services:** codex delta parsing, input normalization, fuzzy pricing ([19ff354](https://github.com/mag123c/toktrack/commit/19ff354ea224245c007bf09d7bf2e7a4f1954db0))

## [1.0.3](https://github.com/mag123c/toktrack/compare/v1.0.2...v1.0.3) (2026-02-09)


### Bug Fixes

* **cache:** bump CACHE_VERSION to 6 for cost calculation changes ([b4daaf7](https://github.com/mag123c/toktrack/commit/b4daaf71606921b73b1554c6b8d055fa490d4ede))

## [1.0.2](https://github.com/mag123c/toktrack/compare/v1.0.1...v1.0.2) (2026-02-09)


### Bug Fixes

* **cache:** use separate .lock file for cross-process synchronization ([235ac38](https://github.com/mag123c/toktrack/commit/235ac38a1533d75b57650714189e1b6c33ec1d01))
* **parser:** improve SAFETY comments, home dir warnings, and UI comment ([7f7fc98](https://github.com/mag123c/toktrack/commit/7f7fc983505c3b2a93141dabb661e36d39e44afa))
* **parser:** skip entries with invalid timestamps instead of using Utc::now() ([89a6999](https://github.com/mag123c/toktrack/commit/89a6999c9aaa2b3c1d449bd1d4f3753cf8e5c1fe))
* **services:** DST-safe midnight calculation in warm_path_since() ([a31d913](https://github.com/mag123c/toktrack/commit/a31d91313f9c933f6878ad14110f0d39443f3713))
* **services:** remove input_tokens double-deduction in cost calculation ([637f939](https://github.com/mag123c/toktrack/commit/637f939d01015d12d1e612b3512380589e92244c))
* **services:** trust Some(0.0) cost instead of recalculating ([9c75257](https://github.com/mag123c/toktrack/commit/9c75257a94ef90f9ebf3ef489e9a2a868903b219))

## [1.0.1](https://github.com/mag123c/toktrack/compare/v1.0.0...v1.0.1) (2026-02-09)


### Bug Fixes

* **cache:** use date boundary instead of sliding window for warm path ([4ad3fde](https://github.com/mag123c/toktrack/commit/4ad3fde16b6f636c7037baf9ff8500e3afd9d6a9))
* **tui:** use Fill constraint for heatmap to prevent source bars clipping ([0e9e269](https://github.com/mag123c/toktrack/commit/0e9e26989dd39b9435d07ff3a8b03af83f735c6a))


### Refactoring

* **tui:** dynamic visible rows and simplified source detail ([3c1f5ca](https://github.com/mag123c/toktrack/commit/3c1f5ca9412d363324dff92eb6ce28b4a938f6a8))

## [1.0.0](https://github.com/mag123c/toktrack/compare/v1.0.0...v1.0.0) (2026-02-09)


### Bug Fixes

* **cache:** use date boundary instead of sliding window for warm path ([4ad3fde](https://github.com/mag123c/toktrack/commit/4ad3fde16b6f636c7037baf9ff8500e3afd9d6a9))
* **tui:** use Fill constraint for heatmap to prevent source bars clipping ([0e9e269](https://github.com/mag123c/toktrack/commit/0e9e26989dd39b9435d07ff3a8b03af83f735c6a))


### Refactoring

* **tui:** dynamic visible rows and simplified source detail ([3c1f5ca](https://github.com/mag123c/toktrack/commit/3c1f5ca9412d363324dff92eb6ce28b4a938f6a8))

## [1.0.0](https://github.com/mag123c/toktrack/compare/v1.0.0...v1.0.0) (2026-02-09)


### Bug Fixes

* **cache:** use date boundary instead of sliding window for warm path ([4ad3fde](https://github.com/mag123c/toktrack/commit/4ad3fde16b6f636c7037baf9ff8500e3afd9d6a9))
* **tui:** use Fill constraint for heatmap to prevent source bars clipping ([0e9e269](https://github.com/mag123c/toktrack/commit/0e9e26989dd39b9435d07ff3a8b03af83f735c6a))

## [1.0.0](https://github.com/mag123c/toktrack/compare/v1.0.0...v1.0.0) (2026-02-09)


### Bug Fixes

* **cache:** use date boundary instead of sliding window for warm path ([4ad3fde](https://github.com/mag123c/toktrack/commit/4ad3fde16b6f636c7037baf9ff8500e3afd9d6a9))
* **tui:** use Fill constraint for heatmap to prevent source bars clipping ([0e9e269](https://github.com/mag123c/toktrack/commit/0e9e26989dd39b9435d07ff3a8b03af83f735c6a))

## [1.0.0](https://github.com/mag123c/toktrack/compare/v0.1.52...v1.0.0) (2026-02-09)


### ⚠ BREAKING CHANGES

* first stable release

### Features

* release v1.0.0 with updated demo ([8c383ae](https://github.com/mag123c/toktrack/commit/8c383aeb363494a3c07af9e85d89d0050a03b3ea))

## [0.1.52](https://github.com/mag123c/toktrack/compare/v0.1.51...v0.1.52) (2026-02-09)


### Features

* **tui:** add source detail drill-down view ([aebd0bc](https://github.com/mag123c/toktrack/commit/aebd0bc15e1dc7fe3575d9216b4fbf4e0a955222))


### Refactoring

* **tui:** 3-tab split with overview cleanup ([f0fa8b5](https://github.com/mag123c/toktrack/commit/f0fa8b54a9ff28bcf9027d78026935eed05b8e24))

## [0.1.51](https://github.com/mag123c/toktrack/compare/v0.1.50...v0.1.51) (2026-02-06)


### Bug Fixes

* **services:** recalculate cost when JSONL costUSD is zero ([edca8b4](https://github.com/mag123c/toktrack/commit/edca8b4bec87a82d8d94b1fecd96e060ea7c174d))

## [0.1.50](https://github.com/mag123c/toktrack/compare/v0.1.49...v0.1.50) (2026-02-06)


### Bug Fixes

* **services:** check cache version before warm path entry ([ba7d862](https://github.com/mag123c/toktrack/commit/ba7d8624245117151558b5564d7b039ca84422cb))

## [0.1.49](https://github.com/mag123c/toktrack/compare/v0.1.48...v0.1.49) (2026-02-06)


### Bug Fixes

* **services:** fallback to cold path on version mismatch ([b5a59bb](https://github.com/mag123c/toktrack/commit/b5a59bb660b67f16582ef24cd2096568bd7f548b))

## [0.1.48](https://github.com/mag123c/toktrack/compare/v0.1.47...v0.1.48) (2026-02-06)


### Bug Fixes

* **cache:** preserve historical data on version mismatch ([c4420e0](https://github.com/mag123c/toktrack/commit/c4420e0bef9bf495039ef1666df74a4fec5149c7))

## [0.1.47](https://github.com/mag123c/toktrack/compare/v0.1.46...v0.1.47) (2026-02-06)


### Features

* **cache:** add version-based cache invalidation ([e6b4310](https://github.com/mag123c/toktrack/commit/e6b43103ffcbada35f69091a557cbce791932d3b))

## [0.1.46](https://github.com/mag123c/toktrack/compare/v0.1.45...v0.1.46) (2026-02-06)


### Bug Fixes

* **cli:** add DRAFT/PLAN steps to clarify shallow path and fix plan_file location ([f0786bb](https://github.com/mag123c/toktrack/commit/f0786bb546c5fa68cc74be60e70efe6fb2abb074))
* **services:** use local timezone for daily usage grouping ([ccd35d4](https://github.com/mag123c/toktrack/commit/ccd35d4663753d80fc0b75d8d9a08036e4a00c65))

## [0.1.45](https://github.com/mag123c/toktrack/compare/v0.1.44...v0.1.45) (2026-02-06)


### Bug Fixes

* **services:** refresh expired pricing cache on startup ([7d25147](https://github.com/mag123c/toktrack/commit/7d25147ee675bc920d515c46aa8e261007aa69ac))

## [0.1.44](https://github.com/mag123c/toktrack/compare/v0.1.43...v0.1.44) (2026-02-06)


### Features

* add workflow skills and hooks ([5942686](https://github.com/mag123c/toktrack/commit/59426864d69604056eab4134025f2d306cbad4ed))
* **cli:** add weekly/monthly subcommands, TUI-first dispatch ([5a6ef44](https://github.com/mag123c/toktrack/commit/5a6ef44df5d249eb4425de854f5ba202fc14698c))
* **parser:** add CLIParser trait and ClaudeCodeParser ([b0ea9a6](https://github.com/mag123c/toktrack/commit/b0ea9a697c8d5b6f41daa30e99df449340da829e))
* **parser:** add multi-CLI support (Codex + Gemini) ([#12](https://github.com/mag123c/toktrack/issues/12)) ([dae499e](https://github.com/mag123c/toktrack/commit/dae499e04da775791d3a34d6a5678f7a35c34633))
* **parser:** add OpenCode CLI support ([cd503da](https://github.com/mag123c/toktrack/commit/cd503da77623fa9e57b9c512c661131a47007e18))
* **parser:** CLIParser trait and ClaudeCodeParser implementation ([ecaad8b](https://github.com/mag123c/toktrack/commit/ecaad8b020f0517636856e4213099a269cd69ee1))
* **services:** add model normalizer and source usage aggregation ([ad1eab8](https://github.com/mag123c/toktrack/commit/ad1eab814a238e39f69aae9beff55a511c277dae))
* **services:** add npm update checker for TUI startup ([247a8d7](https://github.com/mag123c/toktrack/commit/247a8d74d3157761bc96f78acf035689607bc7d4))
* **skills:** add /next skill for session start ([1bf5b25](https://github.com/mag123c/toktrack/commit/1bf5b25599a89885ee4badcc126579caf7a0ef82))
* **tui:** add dim overlay for update popups ([dfa13ba](https://github.com/mag123c/toktrack/commit/dfa13babc1d88f8a8a37b4116013213e8b5095d2))
* **tui:** add display_name() for human-readable model names ([7b21c19](https://github.com/mag123c/toktrack/commit/7b21c19e24386d5fddad36e4cbe04f18441586e4))
* **tui:** add model breakdown popup for Daily tab ([6b8ac4a](https://github.com/mag123c/toktrack/commit/6b8ac4ac2cb7015faf059c40bdcc62fd9ca750a3))
* **tui:** add quit confirmation popup ([21a0f12](https://github.com/mag123c/toktrack/commit/21a0f12b6377fd4b0e0a80207b604038ad17627a))
* **tui:** add theme auto-detection and responsive daily columns ([d2c162a](https://github.com/mag123c/toktrack/commit/d2c162a72c75bc5a6a0fe029c7becd1e6cbe4f48))
* **tui:** add weekly/monthly view modes to Daily tab ([45eab98](https://github.com/mag123c/toktrack/commit/45eab98a5dd5cd7c2d9b7802bcfb7a2fbabe201a))
* **tui:** complete TUI implementation with CLI commands and npm wrapper ([#11](https://github.com/mag123c/toktrack/issues/11)) ([09ff79c](https://github.com/mag123c/toktrack/commit/09ff79c6b1aaeba3950025690b6f529a9a17df2d))
* **tui:** display version in loading screen and help popup ([af33c6a](https://github.com/mag123c/toktrack/commit/af33c6a9ca0341fe574c4fdfb5706e0cc8854fbc))
* **tui:** improve spike colors, tab order, and daily view UX ([0b01efa](https://github.com/mag123c/toktrack/commit/0b01efa96b94974feebbae7fb84b19b1d8ab59ff))
* **tui:** improve UI responsiveness and alignment ([53f838f](https://github.com/mag123c/toktrack/commit/53f838fe45171cb376ce69d01ffd02cd91050274))
* **tui:** move update notification to in-TUI overlay popup ([f646a55](https://github.com/mag123c/toktrack/commit/f646a5576b666d936e2680cea791b86eda88ae88))
* **tui:** replace update popup key hints with arrow-select UI ([48ab39c](https://github.com/mag123c/toktrack/commit/48ab39c19642294f69383baa1defd750cfb07765))
* **tui:** visual spike detection in daily view cost column ([75cf377](https://github.com/mag123c/toktrack/commit/75cf377f38aa5faeeac96e4abd60e4c5fd8511f9)), closes [#46](https://github.com/mag123c/toktrack/issues/46)


### Bug Fixes

* **ci:** add workflow_dispatch trigger to release workflow ([8429f69](https://github.com/mag123c/toktrack/commit/8429f69b79d39204f7ef0370f9bb5bb63e132455))
* **ci:** extract PR number from release-please JSON output ([ac3d6c7](https://github.com/mag123c/toktrack/commit/ac3d6c7a78d3faf8299b867aa0bc50ecbc3b5095))
* **ci:** handle GITHUB_TOKEN merge not triggering new workflows ([46a1a82](https://github.com/mag123c/toktrack/commit/46a1a82cd395a5541e961ac70bce4c73fb8f1943))
* **ci:** prefer post-merge tag in release outputs and remove crates.io badge ([b25e303](https://github.com/mag123c/toktrack/commit/b25e303da3f7cd058d09774852d92e2676a1968e))
* **ci:** support manual release build for specific tags ([eae4972](https://github.com/mag123c/toktrack/commit/eae4972fb01e319b2b0056c4379647bd4b0bd64f))
* **ci:** trigger release workflow from release-please and fix cross build ([81f88b2](https://github.com/mag123c/toktrack/commit/81f88b2d1df779668be140c1708af91597ccf173))
* **ci:** trigger release workflow on GitHub release events ([cc5a8c3](https://github.com/mag123c/toktrack/commit/cc5a8c3ffe8ccd45065d42340dd9780972c39c97))
* **ci:** use workflow_call instead of workflow_dispatch for release chain ([6d36aa1](https://github.com/mag123c/toktrack/commit/6d36aa1f67ef1cc385d99fd6b92081a00eedcdab))
* **deps:** use rustls-tls for cross-compile compatibility ([1213118](https://github.com/mag123c/toktrack/commit/1213118dc738148a3e9bd6d936d90c9a406239a0))
* **docs:** correct performance stack description (simd-json + rayon, not ratatui) ([dd80b13](https://github.com/mag123c/toktrack/commit/dd80b13e1d3ef2e0f90bdd5f6b10cf78b7ecf12a))
* **docs:** improve README with 1000x performance highlight and data preservation warning ([b2c81b5](https://github.com/mag123c/toktrack/commit/b2c81b587feeb24b65ece15a54bd76138c41c592))
* **docs:** trigger release for readme updates ([25840e8](https://github.com/mag123c/toktrack/commit/25840e82a92091924c3eae62dcedfd9aa35475d9))
* **parser:** restore ParserRegistry in TUI and filter synthetic models ([aa6abc3](https://github.com/mag123c/toktrack/commit/aa6abc328638d1adca84e16de8bc971dcda7ac1f))
* **parser:** use last cumulative total_token_usage for Codex sessions ([db3b1ca](https://github.com/mag123c/toktrack/commit/db3b1cabf587bd994f2eadbf19f93e5f7bf6459a))
* **parser:** use message-level model in Gemini parser ([d58d119](https://github.com/mag123c/toktrack/commit/d58d11946d07b71a3c3f43f7770b869873f69e5e))
* **parser:** use Unix timestamp for OpenCode time.created ([4d0e28f](https://github.com/mag123c/toktrack/commit/4d0e28fb8696455ea01c89c2bef022d25520186e))
* **parser:** use XDG standard path for OpenCode data directory ([9f48c99](https://github.com/mag123c/toktrack/commit/9f48c993837faaf84b4c7fd8f814173ec3de3232))
* **tui:** color-separate model count - primary=accent, count=muted ([5354a12](https://github.com/mag123c/toktrack/commit/5354a12ad93fc5126e4212ab37af5ed75a9a992c))
* **tui:** filter zero-token models in breakdown popup and daily list ([fb56e3c](https://github.com/mag123c/toktrack/commit/fb56e3cf75f0e799872b033a94d4b49bdddd3f8f))
* **tui:** improve update popup readability and model name parsing ([feee66e](https://github.com/mag123c/toktrack/commit/feee66e6d447ee58bd3a4ac7172b6aaa48a63a24))
* **tui:** QA feedback - footer keys, help, quit colors, cache migration ([8adf0cd](https://github.com/mag123c/toktrack/commit/8adf0cd0cb9b72eaae319222c05054f2130763ce))
* **tui:** QA Round 2 - quit popup, daily columns, model display ([2ecee53](https://github.com/mag123c/toktrack/commit/2ecee532eafa431e3dd3065d1c387b589c7947f4))
* **tui:** remove q/Esc quit triggers, use Ctrl+C only ([0a24603](https://github.com/mag123c/toktrack/commit/0a246030338081344bdc15c50d301f515355fea0))
* **tui:** reverse daily view sort order and initial scroll position ([cd137db](https://github.com/mag123c/toktrack/commit/cd137dbe53ead5e5fa6f82981d0ed2b32f155e47))
* **tui:** update popup styling - LightGreen selection, two-line hints ([85a175b](https://github.com/mag123c/toktrack/commit/85a175bf2efab097ccd041fcab871c8f524f9323))
* **tui:** use ANSI 256 colors and center-align heatmap ([98fc984](https://github.com/mag123c/toktrack/commit/98fc984dd6320eb866d3290d3c60d74bee15f950))


### Performance

* **parser:** parser benchmark and optimization ([#10](https://github.com/mag123c/toktrack/issues/10)) ([c1fe0e9](https://github.com/mag123c/toktrack/commit/c1fe0e962f856dce5b359f5b5e5a3bf26bd30f18))
* **services:** cache-first loading pipeline for TUI and CLI ([04cd85e](https://github.com/mag123c/toktrack/commit/04cd85ea09a963ee5287dbafbf10df883936399a))


### Refactoring

* **assets:** replace logo with pixel-style SVG ([f8addcd](https://github.com/mag123c/toktrack/commit/f8addcdf3fb29f67a7148ec86ab6986040f22ee4))
* multi-LLM code review fixes ([#59](https://github.com/mag123c/toktrack/issues/59)) ([799b6df](https://github.com/mag123c/toktrack/commit/799b6dfd2dd21ea1eeaaa6d3e074fc5a4c25f958))
* **services:** add DataLoaderService to consolidate data loading ([9d42fa3](https://github.com/mag123c/toktrack/commit/9d42fa31cfd5829de310be4943740eb69bac9624))

## [0.1.43](https://github.com/mag123c/toktrack/compare/v0.1.42...v0.1.43) (2026-02-06)


### Refactoring

* multi-LLM code review fixes ([#59](https://github.com/mag123c/toktrack/issues/59)) ([799b6df](https://github.com/mag123c/toktrack/commit/799b6dfd2dd21ea1eeaaa6d3e074fc5a4c25f958))

## [0.1.42](https://github.com/mag123c/toktrack/compare/v0.1.41...v0.1.42) (2026-02-06)


### Bug Fixes

* **tui:** improve update popup readability and model name parsing ([feee66e](https://github.com/mag123c/toktrack/commit/feee66e6d447ee58bd3a4ac7172b6aaa48a63a24))

## [0.1.41](https://github.com/mag123c/toktrack/compare/v0.1.40...v0.1.41) (2026-02-06)


### Features

* **tui:** improve spike colors, tab order, and daily view UX ([0b01efa](https://github.com/mag123c/toktrack/commit/0b01efa96b94974feebbae7fb84b19b1d8ab59ff))
* **tui:** visual spike detection in daily view cost column ([75cf377](https://github.com/mag123c/toktrack/commit/75cf377f38aa5faeeac96e4abd60e4c5fd8511f9)), closes [#46](https://github.com/mag123c/toktrack/issues/46)

## [0.1.40](https://github.com/mag123c/toktrack/compare/v0.1.39...v0.1.40) (2026-02-05)


### Bug Fixes

* **tui:** color-separate model count - primary=accent, count=muted ([5354a12](https://github.com/mag123c/toktrack/commit/5354a12ad93fc5126e4212ab37af5ed75a9a992c))
* **tui:** filter zero-token models in breakdown popup and daily list ([fb56e3c](https://github.com/mag123c/toktrack/commit/fb56e3cf75f0e799872b033a94d4b49bdddd3f8f))

## [0.1.39](https://github.com/mag123c/toktrack/compare/v0.1.38...v0.1.39) (2026-02-05)


### Bug Fixes

* **tui:** update popup styling - LightGreen selection, two-line hints ([85a175b](https://github.com/mag123c/toktrack/commit/85a175bf2efab097ccd041fcab871c8f524f9323))

## [0.1.38](https://github.com/mag123c/toktrack/compare/v0.1.37...v0.1.38) (2026-02-05)


### Bug Fixes

* **tui:** QA feedback - footer keys, help, quit colors, cache migration ([8adf0cd](https://github.com/mag123c/toktrack/commit/8adf0cd0cb9b72eaae319222c05054f2130763ce))
* **tui:** QA Round 2 - quit popup, daily columns, model display ([2ecee53](https://github.com/mag123c/toktrack/commit/2ecee532eafa431e3dd3065d1c387b589c7947f4))

## [0.1.37](https://github.com/mag123c/toktrack/compare/v0.1.36...v0.1.37) (2026-02-05)


### Features

* **tui:** add display_name() for human-readable model names ([7b21c19](https://github.com/mag123c/toktrack/commit/7b21c19e24386d5fddad36e4cbe04f18441586e4))
* **tui:** add model breakdown popup for Daily tab ([6b8ac4a](https://github.com/mag123c/toktrack/commit/6b8ac4ac2cb7015faf059c40bdcc62fd9ca750a3))


### Bug Fixes

* **parser:** use message-level model in Gemini parser ([d58d119](https://github.com/mag123c/toktrack/commit/d58d11946d07b71a3c3f43f7770b869873f69e5e))
* **tui:** remove q/Esc quit triggers, use Ctrl+C only ([0a24603](https://github.com/mag123c/toktrack/commit/0a246030338081344bdc15c50d301f515355fea0))


### Refactoring

* **services:** add DataLoaderService to consolidate data loading ([9d42fa3](https://github.com/mag123c/toktrack/commit/9d42fa31cfd5829de310be4943740eb69bac9624))

## [0.1.36](https://github.com/mag123c/toktrack/compare/v0.1.35...v0.1.36) (2026-02-05)


### Features

* **tui:** add quit confirmation popup ([21a0f12](https://github.com/mag123c/toktrack/commit/21a0f12b6377fd4b0e0a80207b604038ad17627a))

## [0.1.35](https://github.com/mag123c/toktrack/compare/v0.1.34...v0.1.35) (2026-02-05)


### Features

* **services:** add model normalizer and source usage aggregation ([ad1eab8](https://github.com/mag123c/toktrack/commit/ad1eab814a238e39f69aae9beff55a511c277dae))


### Refactoring

* **assets:** replace logo with pixel-style SVG ([f8addcd](https://github.com/mag123c/toktrack/commit/f8addcdf3fb29f67a7148ec86ab6986040f22ee4))

## [0.1.34](https://github.com/mag123c/toktrack/compare/v0.1.33...v0.1.34) (2026-02-05)


### Bug Fixes

* **parser:** use XDG standard path for OpenCode data directory ([9f48c99](https://github.com/mag123c/toktrack/commit/9f48c993837faaf84b4c7fd8f814173ec3de3232))

## [0.1.33](https://github.com/mag123c/toktrack/compare/v0.1.32...v0.1.33) (2026-02-05)


### Features

* **parser:** add OpenCode CLI support ([cd503da](https://github.com/mag123c/toktrack/commit/cd503da77623fa9e57b9c512c661131a47007e18))


### Bug Fixes

* **docs:** correct performance stack description (simd-json + rayon, not ratatui) ([dd80b13](https://github.com/mag123c/toktrack/commit/dd80b13e1d3ef2e0f90bdd5f6b10cf78b7ecf12a))
* **parser:** use Unix timestamp for OpenCode time.created ([4d0e28f](https://github.com/mag123c/toktrack/commit/4d0e28fb8696455ea01c89c2bef022d25520186e))

## [0.1.32](https://github.com/mag123c/toktrack/compare/v0.1.31...v0.1.32) (2026-02-04)


### Bug Fixes

* **docs:** improve README with 1000x performance highlight and data preservation warning ([b2c81b5](https://github.com/mag123c/toktrack/commit/b2c81b587feeb24b65ece15a54bd76138c41c592))

## [0.1.31](https://github.com/mag123c/toktrack/compare/v0.1.30...v0.1.31) (2026-02-03)


### Features

* **tui:** add dim overlay for update popups ([dfa13ba](https://github.com/mag123c/toktrack/commit/dfa13babc1d88f8a8a37b4116013213e8b5095d2))

## [0.1.30](https://github.com/mag123c/toktrack/compare/v0.1.29...v0.1.30) (2026-02-03)


### Bug Fixes

* **docs:** trigger release for readme updates ([25840e8](https://github.com/mag123c/toktrack/commit/25840e82a92091924c3eae62dcedfd9aa35475d9))

## [0.1.29](https://github.com/mag123c/toktrack/compare/v0.1.28...v0.1.29) (2026-02-02)


### Bug Fixes

* **ci:** prefer post-merge tag in release outputs and remove crates.io badge ([b25e303](https://github.com/mag123c/toktrack/commit/b25e303da3f7cd058d09774852d92e2676a1968e))

## [0.1.28](https://github.com/mag123c/toktrack/compare/v0.1.27...v0.1.28) (2026-02-02)


### Bug Fixes

* **ci:** handle GITHUB_TOKEN merge not triggering new workflows ([46a1a82](https://github.com/mag123c/toktrack/commit/46a1a82cd395a5541e961ac70bce4c73fb8f1943))

## [0.1.27](https://github.com/mag123c/toktrack/compare/v0.1.26...v0.1.27) (2026-02-02)


### Features

* **tui:** add theme auto-detection and responsive daily columns ([d2c162a](https://github.com/mag123c/toktrack/commit/d2c162a72c75bc5a6a0fe029c7becd1e6cbe4f48))

## [0.1.26](https://github.com/mag123c/toktrack/compare/v0.1.25...v0.1.26) (2026-02-01)


### Documentation

* **conventions:** remove insta snapshot reference ([087419a](https://github.com/mag123c/toktrack/commit/087419a42c26289145b3a061fcca8d26eaa37ff1))

## [0.1.25](https://github.com/mag123c/toktrack/compare/v0.1.24...v0.1.25) (2026-02-01)


### Documentation

* **perf:** update benchmark numbers to current measurements ([8570f9c](https://github.com/mag123c/toktrack/commit/8570f9cfeccf9b7aa373b6289672e9a01b965705))

## [0.1.24](https://github.com/mag123c/toktrack/compare/v0.1.23...v0.1.24) (2026-02-01)


### Documentation

* **seo:** optimize repo metadata and README for discoverability ([2660ba5](https://github.com/mag123c/toktrack/commit/2660ba5e051fa44f06467aca026b82443e1f4ab4))

## [0.1.23](https://github.com/mag123c/toktrack/compare/v0.1.22...v0.1.23) (2026-01-31)


### Documentation

* add logo and center-align README header ([d95b5fc](https://github.com/mag123c/toktrack/commit/d95b5fcd527fe3846bec93ea0822fe5db41019bc))

## [0.1.22](https://github.com/mag123c/toktrack/compare/v0.1.21...v0.1.22) (2026-01-30)


### Documentation

* **skills:** add adaptive depth routing to clarify skill ([2c8d030](https://github.com/mag123c/toktrack/commit/2c8d0301e6dac83ccfc5e58e9ee276702107e55b))

## [0.1.21](https://github.com/mag123c/toktrack/compare/v0.1.20...v0.1.21) (2026-01-30)


### Bug Fixes

* **parser:** use last cumulative total_token_usage for Codex sessions ([db3b1ca](https://github.com/mag123c/toktrack/commit/db3b1cabf587bd994f2eadbf19f93e5f7bf6459a))

## [0.1.20](https://github.com/mag123c/toktrack/compare/v0.1.19...v0.1.20) (2026-01-30)


### Documentation

* add development motivation tagline to all READMEs ([5d2b1f4](https://github.com/mag123c/toktrack/commit/5d2b1f4f4c85f1b42f0a56757a899ff19384a664))

## [0.1.19](https://github.com/mag123c/toktrack/compare/v0.1.18...v0.1.19) (2026-01-30)


### Documentation

* overhaul README with badges, architecture diagram, and updated benchmarks ([b204492](https://github.com/mag123c/toktrack/commit/b20449235b7f8a2a63b1edcf524d1ecb364ad326))

## [0.1.18](https://github.com/mag123c/toktrack/compare/v0.1.17...v0.1.18) (2026-01-29)


### Features

* **tui:** replace update popup key hints with arrow-select UI ([48ab39c](https://github.com/mag123c/toktrack/commit/48ab39c19642294f69383baa1defd750cfb07765))

## [0.1.17](https://github.com/mag123c/toktrack/compare/v0.1.16...v0.1.17) (2026-01-29)


### Features

* **cli:** add weekly/monthly subcommands, TUI-first dispatch ([5a6ef44](https://github.com/mag123c/toktrack/commit/5a6ef44df5d249eb4425de854f5ba202fc14698c))


### Performance

* **services:** cache-first loading pipeline for TUI and CLI ([04cd85e](https://github.com/mag123c/toktrack/commit/04cd85ea09a963ee5287dbafbf10df883936399a))

## [0.1.16](https://github.com/mag123c/toktrack/compare/v0.1.15...v0.1.16) (2026-01-29)


### Features

* **tui:** move update notification to in-TUI overlay popup ([f646a55](https://github.com/mag123c/toktrack/commit/f646a5576b666d936e2680cea791b86eda88ae88))

## [0.1.15](https://github.com/mag123c/toktrack/compare/v0.1.14...v0.1.15) (2026-01-29)


### Bug Fixes

* **ci:** use workflow_call instead of workflow_dispatch for release chain ([6d36aa1](https://github.com/mag123c/toktrack/commit/6d36aa1f67ef1cc385d99fd6b92081a00eedcdab))

## [0.1.14](https://github.com/mag123c/toktrack/compare/v0.1.13...v0.1.14) (2026-01-29)


### Documentation

* **docs:** update CI/CD docs, README, and add blog draft ([493d2e9](https://github.com/mag123c/toktrack/commit/493d2e982fa41c44225320d0b2a3b7439dccb574))

## [0.1.13](https://github.com/mag123c/toktrack/compare/v0.1.12...v0.1.13) (2026-01-29)


### Bug Fixes

* **ci:** trigger release workflow from release-please and fix cross build ([81f88b2](https://github.com/mag123c/toktrack/commit/81f88b2d1df779668be140c1708af91597ccf173))

## [0.1.12](https://github.com/mag123c/toktrack/compare/v0.1.11...v0.1.12) (2026-01-29)


### Features

* **services:** add npm update checker for TUI startup ([247a8d7](https://github.com/mag123c/toktrack/commit/247a8d74d3157761bc96f78acf035689607bc7d4))
* **tui:** add weekly/monthly view modes to Daily tab ([45eab98](https://github.com/mag123c/toktrack/commit/45eab98a5dd5cd7c2d9b7802bcfb7a2fbabe201a))


### Documentation

* **npm:** add README and expand keywords for npm discovery ([b0acdb1](https://github.com/mag123c/toktrack/commit/b0acdb1510b63cd165582c1610767d0d56ee0e9d))

## [0.1.11](https://github.com/mag123c/toktrack/compare/v0.1.10...v0.1.11) (2026-01-28)


### Documentation

* **docs:** convert AI context to English, remove redundant comments ([53ceb52](https://github.com/mag123c/toktrack/commit/53ceb5270c60cf9137a0f45233040ab3ff20eb8c))

## [0.1.10](https://github.com/mag123c/toktrack/compare/v0.1.9...v0.1.10) (2026-01-28)


### Bug Fixes

* **ci:** support manual release build for specific tags ([eae4972](https://github.com/mag123c/toktrack/commit/eae4972fb01e319b2b0056c4379647bd4b0bd64f))

## [0.1.9](https://github.com/mag123c/toktrack/compare/v0.1.8...v0.1.9) (2026-01-28)


### Bug Fixes

* **ci:** add workflow_dispatch trigger to release workflow ([8429f69](https://github.com/mag123c/toktrack/commit/8429f69b79d39204f7ef0370f9bb5bb63e132455))

## [0.1.8](https://github.com/mag123c/toktrack/compare/v0.1.7...v0.1.8) (2026-01-28)


### Bug Fixes

* **ci:** trigger release workflow on GitHub release events ([cc5a8c3](https://github.com/mag123c/toktrack/commit/cc5a8c3ffe8ccd45065d42340dd9780972c39c97))

## [0.1.7](https://github.com/mag123c/toktrack/compare/v0.1.6...v0.1.7) (2026-01-28)


### Bug Fixes

* **parser:** restore ParserRegistry in TUI and filter synthetic models ([aa6abc3](https://github.com/mag123c/toktrack/commit/aa6abc328638d1adca84e16de8bc971dcda7ac1f))

## [0.1.6](https://github.com/mag123c/toktrack/compare/v0.1.5...v0.1.6) (2026-01-28)


### Features

* **tui:** display version in loading screen and help popup ([af33c6a](https://github.com/mag123c/toktrack/commit/af33c6a9ca0341fe574c4fdfb5706e0cc8854fbc))

## [0.1.5](https://github.com/mag123c/toktrack/compare/v0.1.4...v0.1.5) (2026-01-28)


### Bug Fixes

* **tui:** reverse daily view sort order and initial scroll position ([cd137db](https://github.com/mag123c/toktrack/commit/cd137dbe53ead5e5fa6f82981d0ed2b32f155e47))

## [0.1.4](https://github.com/mag123c/toktrack/compare/v0.1.3...v0.1.4) (2026-01-28)


### Features

* add workflow skills and hooks ([5942686](https://github.com/mag123c/toktrack/commit/59426864d69604056eab4134025f2d306cbad4ed))
* **parser:** add CLIParser trait and ClaudeCodeParser ([b0ea9a6](https://github.com/mag123c/toktrack/commit/b0ea9a697c8d5b6f41daa30e99df449340da829e))
* **parser:** add multi-CLI support (Codex + Gemini) ([#12](https://github.com/mag123c/toktrack/issues/12)) ([dae499e](https://github.com/mag123c/toktrack/commit/dae499e04da775791d3a34d6a5678f7a35c34633))
* **parser:** CLIParser trait and ClaudeCodeParser implementation ([ecaad8b](https://github.com/mag123c/toktrack/commit/ecaad8b020f0517636856e4213099a269cd69ee1))
* **skills:** add /next skill for session start ([1bf5b25](https://github.com/mag123c/toktrack/commit/1bf5b25599a89885ee4badcc126579caf7a0ef82))
* **tui:** complete TUI implementation with CLI commands and npm wrapper ([#11](https://github.com/mag123c/toktrack/issues/11)) ([09ff79c](https://github.com/mag123c/toktrack/commit/09ff79c6b1aaeba3950025690b6f529a9a17df2d))
* **tui:** improve UI responsiveness and alignment ([53f838f](https://github.com/mag123c/toktrack/commit/53f838fe45171cb376ce69d01ffd02cd91050274))


### Bug Fixes

* **ci:** extract PR number from release-please JSON output ([ac3d6c7](https://github.com/mag123c/toktrack/commit/ac3d6c7a78d3faf8299b867aa0bc50ecbc3b5095))
* **deps:** use rustls-tls for cross-compile compatibility ([1213118](https://github.com/mag123c/toktrack/commit/1213118dc738148a3e9bd6d936d90c9a406239a0))
* **tui:** use ANSI 256 colors and center-align heatmap ([98fc984](https://github.com/mag123c/toktrack/commit/98fc984dd6320eb866d3290d3c60d74bee15f950))


### Performance

* **parser:** parser benchmark and optimization ([#10](https://github.com/mag123c/toktrack/issues/10)) ([c1fe0e9](https://github.com/mag123c/toktrack/commit/c1fe0e962f856dce5b359f5b5e5a3bf26bd30f18))


### Documentation

* add CI/CD workflow documentation ([0ec07c7](https://github.com/mag123c/toktrack/commit/0ec07c783fdafcaa0a223ffb717474c7df8c7027))
* add commit rules for AI co-authorship ([f5ab12c](https://github.com/mag123c/toktrack/commit/f5ab12c40125c30755db1e649bdf7934e7eada35))
* add planning doc update to wrap workflow ([39c1dcf](https://github.com/mag123c/toktrack/commit/39c1dcfaa537f3db79824fe088b87fe8c025c2b2))
* add workflow auto-transition rules ([ecf96c5](https://github.com/mag123c/toktrack/commit/ecf96c53b54385d5aed66b99fc92d52cc3f1b809))
* add wrap and ai-context update to workflow rules ([868bdb8](https://github.com/mag123c/toktrack/commit/868bdb82df5a2311bebcc774c74683f4a9cfc0fe))
* **architecture:** add file_pattern to CLIParser trait ([4456c43](https://github.com/mag123c/toktrack/commit/4456c430b4b412eb505d7951076ba5639bd23a8b))
* slim down CLAUDE.md to entry point ([51af3f4](https://github.com/mag123c/toktrack/commit/51af3f43837cb85c07a96d8acaa26a058f190fbf))
* update ai-context and CLAUDE.md with workflow ([26fe00b](https://github.com/mag123c/toktrack/commit/26fe00b898a9ab1f1a80e63915d10ba78ffab0c1))

## [0.1.3](https://github.com/mag123c/toktrack/compare/toktrack-v0.1.2...toktrack-v0.1.3) (2026-01-28)


### Features

* **tui:** improve UI responsiveness and alignment ([53f838f](https://github.com/mag123c/toktrack/commit/53f838fe45171cb376ce69d01ffd02cd91050274))

## [0.1.2](https://github.com/mag123c/toktrack/compare/toktrack-v0.1.1...toktrack-v0.1.2) (2026-01-28)


### Features

* add workflow skills and hooks ([5942686](https://github.com/mag123c/toktrack/commit/59426864d69604056eab4134025f2d306cbad4ed))
* **parser:** add CLIParser trait and ClaudeCodeParser ([b0ea9a6](https://github.com/mag123c/toktrack/commit/b0ea9a697c8d5b6f41daa30e99df449340da829e))
* **parser:** add multi-CLI support (Codex + Gemini) ([#12](https://github.com/mag123c/toktrack/issues/12)) ([dae499e](https://github.com/mag123c/toktrack/commit/dae499e04da775791d3a34d6a5678f7a35c34633))
* **parser:** CLIParser trait and ClaudeCodeParser implementation ([ecaad8b](https://github.com/mag123c/toktrack/commit/ecaad8b020f0517636856e4213099a269cd69ee1))
* **skills:** add /next skill for session start ([1bf5b25](https://github.com/mag123c/toktrack/commit/1bf5b25599a89885ee4badcc126579caf7a0ef82))
* **tui:** complete TUI implementation with CLI commands and npm wrapper ([#11](https://github.com/mag123c/toktrack/issues/11)) ([09ff79c](https://github.com/mag123c/toktrack/commit/09ff79c6b1aaeba3950025690b6f529a9a17df2d))


### Bug Fixes

* **deps:** use rustls-tls for cross-compile compatibility ([1213118](https://github.com/mag123c/toktrack/commit/1213118dc738148a3e9bd6d936d90c9a406239a0))
* **tui:** use ANSI 256 colors and center-align heatmap ([98fc984](https://github.com/mag123c/toktrack/commit/98fc984dd6320eb866d3290d3c60d74bee15f950))


### Performance

* **parser:** parser benchmark and optimization ([#10](https://github.com/mag123c/toktrack/issues/10)) ([c1fe0e9](https://github.com/mag123c/toktrack/commit/c1fe0e962f856dce5b359f5b5e5a3bf26bd30f18))


### Documentation

* add commit rules for AI co-authorship ([f5ab12c](https://github.com/mag123c/toktrack/commit/f5ab12c40125c30755db1e649bdf7934e7eada35))
* add planning doc update to wrap workflow ([39c1dcf](https://github.com/mag123c/toktrack/commit/39c1dcfaa537f3db79824fe088b87fe8c025c2b2))
* add workflow auto-transition rules ([ecf96c5](https://github.com/mag123c/toktrack/commit/ecf96c53b54385d5aed66b99fc92d52cc3f1b809))
* add wrap and ai-context update to workflow rules ([868bdb8](https://github.com/mag123c/toktrack/commit/868bdb82df5a2311bebcc774c74683f4a9cfc0fe))
* **architecture:** add file_pattern to CLIParser trait ([4456c43](https://github.com/mag123c/toktrack/commit/4456c430b4b412eb505d7951076ba5639bd23a8b))
* slim down CLAUDE.md to entry point ([51af3f4](https://github.com/mag123c/toktrack/commit/51af3f43837cb85c07a96d8acaa26a058f190fbf))
* update ai-context and CLAUDE.md with workflow ([26fe00b](https://github.com/mag123c/toktrack/commit/26fe00b898a9ab1f1a80e63915d10ba78ffab0c1))

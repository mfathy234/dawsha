# Dawsha in native Rust

Decision proposal · 15 December 2026, updated 19 December 2026 for 1.16.1–1.16.5 · baseline [v1.16.5 at 6689dc15](https://github.com/mfathy234/dawsha/releases/tag/v1.16.5) (first drafted against [PR #74 at 4e79d3ce](https://github.com/mfathy234/dawsha/pull/74)) · Windows x64 first

Build a second desktop executable in this repository. Keep shipping Electron while proving the native app. Fund the first **six engineer-weeks** before committing to replacement. The first decision is whether a small, reliable native app can run real Dawsha sessions and edit code within budget. Replacing every feature will take much longer.

The first demo opens a copy of a project, starts Claude Code, Codex, Antigravity and a shell, displays mixed Arabic and English, edits a file, then kills and restarts the window. The same processes should still be running, the cursor and selection should make sense, and no command should run twice. Measure the installed build during that demo.

## What counts as success

The desktop shell, controls, terminal, editor, application logic and process supervision run in Rust. No Electron, bundled Chromium, Monaco, xterm.js or general Node runtime in the base desktop download. Native here means a compiled, locally drawn UI. An embedded browser for browsing websites remains a separate capability. The phone remains a web client. External agents, language servers, debuggers and project runtimes may use other languages. Document each exception and its cost.

The [1.16.5 Windows setup](https://github.com/mfathy234/dawsha/releases/tag/v1.16.5) weighs 152,890,826 bytes (145.8 MiB) and the portable executable 152,667,101 bytes (145.6 MiB). That is 18.4 MiB more than [1.15.2](https://github.com/mfathy234/dawsha/releases/tag/v1.15.2) (133,581,953 bytes, 127.4 MiB), grown by the 1.16 IDE, Missions, Databases, Tools, Relay chat and the companion. **Memory and latency for 1.16.5 are unmeasured.** Build the exact tagged revision and measure it as the fixed baseline. 1.16 already reduces background work, shares a sampler and spills large responses to disk. Compare against those improvements. Track later Electron releases alongside the fixed baseline, and re-pin the baseline only by an explicit decision.

| Proposed release gate | Measurement |
|---|---|
| Base Windows installer ≤40 MiB and at least 50% smaller than 1.16.5 | Same architecture, release optimization, compression and signing conditions. Measure installed bytes, portable executable and update payload separately. |
| No download sleight of hand | Publish cumulative network and disk bytes for clean install, first terminal, first TypeScript edit, first debug and all tools. First terminal works offline with installed shells. First TypeScript workflow must still total less than the equivalent Electron setup. |
| At least 50% less idle private memory, 35% less with nine streaming panes | Include UI, supervisor, workers, resident helpers and browser processes. Report shared and GPU memory separately. Show a second total including identical external agents, servers and adapters. Require no regression in that total for equivalent workflows. |
| Responsive during output | 95th percentile key-to-visible-echo ≤50 ms and no worse than baseline. Record cold start to first usable prompt, switch latency, idle CPU and dropped frames. Block regressions over 10% on those timings. |
| Predictable lifetime | 8-hour stream, 100 open/close cycles, 20 forced window restarts. Zero lost or duplicated accepted input in the controlled echo test, orphaned jobs after explicit quit, corrupted files or leaked secrets. After warm-up and cleanup, retained private memory growth ≤10 MiB over the final four hours with fixed scrollback. |

These are targets, not forecasts. Use the same pinned machine, OS, GPU driver, power mode, workspace and inputs. Alternate ten runs per build, report median and range per scenario, collect at least 500 key samples across runs. Measure private committed bytes by process tree on Windows and report working set too. Sample every second, record peak and settled values. Track macOS footprint and Linux proportional set size against their own baselines.

Reuse `tests/perf/loadHarness.ts` (16 projects, nine panes), `tests/support/streamAgent.cjs` and `tests/perf/load.spec.ts` (45 seconds, default rate 30 KB/s). Keep Node in the test harness. Replace DOM probes with identical external input and frame capture on both builds. Include empty idle after 60 seconds, one pane, nine panes, hidden window, Files with language server, debugging, large HTTP response, browser open/closed, a database result grid, the Home Board, the companion animating, the Mini window open, a running mission with two workers and post-close idle. Store raw samples, build hashes and configuration with every result. Mark missing features unmeasured. A partial build can pass a prototype gate only.

## What changed since the first draft

The plan was written against 1.16.0 (PR #74). Releases 1.16.1 to 1.16.5 added the features below. Each one joins the feature ledger with an owner, fixture and acceptance test, in the milestone named.

| Added in | Feature | Milestone |
|---|---|---|
| 1.16.4 | **Antigravity (agy)** as a third agent: discovery on PATH or `%LOCALAPPDATA%\agy`, start, resume, transcript watching, usage, quota errors, working and approval detection | 2 |
| 1.16.4 | **Relay chat**: one conversation passed between Claude Code, Codex and Antigravity, a whole-conversation first join, own-session resume with catch-up, inline or file handovers, one live agent with read-only inactive terminals, the limit card | 2 |
| 1.16.3–1.16.5 | **Companion (Pip)**: vector art with moods, palettes and accessories, idle animations, intro, walking to the pane that needs you, menu, focus timer that holds quiet toasts, away recap, celebrations, limit nudges, quiet hours, one shared state | 2 |
| 1.16.5 | **Mini window rework** (size limits per work area, groups, compact mode, relay switch) and a **tray icon** that shows Pip's state | 2 |
| 1.16.5 | **Board look and Accent** (Emerald or Ember over any theme): the design tokens the native UI must reproduce | 2 |
| 1.16.1–1.16.4 | **Missions**: flow board, planning and imports, agent access through CLI and MCP, verification gates in throwaway checkouts, merge back with conflict undo | 3 |
| 1.16.5 | **Home Board**: Welcome, agent limits, Your day timeline, Needs you, pull request steps, Up next, tokens and the Pip card | 3 |
| 1.16.1–1.16.4 | **Databases**: SQL Server, edit in place, Export, Explain, saved queries per connection | 5 |
| 1.16.4 | **Ask agent** from Services, Databases and the Profiler, with secret masking | 5 |
| 1.16.4 | **HTTP** baselines with a response Diff and the environment Matrix | 5 |
| 1.16.1–1.16.4 | **Tools**: Encrypt & decrypt, Regex tester (time-limited), Text diff, Dev converter | 5 |
| 1.16.1 | **Windows only**: macOS and Linux releases stopped | 7 |

The new features raise the estimate by about 9–14 engineer-weeks: the agent and companion work in milestone 2, Missions and the Home Board in milestone 3, and Databases and Tools in milestone 5. Moving macOS and Linux to an optional milestone takes some of that back.

## Architecture to prove

~~~text
Native window(s)                         Paired phone browser
  pane grid · editor · commands            existing web protocol
          | local, versioned messages             | optional gateway
          +--------------------+------------------+
                               |
                 Rust session supervisor
              one writer per native profile
              /             |               \
  PTYs and screen state   profile and files   on-demand workers
  replay and snapshots    OS secret store     LSP · DAP · DB · HTTP
         |                                        |
  shells and agents                        external toolchains
~~~

**Start with [Iced](https://github.com/iced-rs/iced)** and custom terminal and editor views. Its upstream describes it as experimental. Keep toolkit types out of the core. Test keyboard focus, IME composition, screen readers, high DPI, drag/drop, multiple windows, low-end graphics and software rendering immediately. Compare a second implementation of the same pane in egui only if Iced fails a measured requirement. Reject both if accessibility or resource costs remain unacceptable. A webview shell would leave the editor and terminal rewrite unresolved.

**Use [portable-pty](https://docs.rs/portable-pty/latest/portable_pty/) for the first process prototype** and evaluate the [WezTerm](https://github.com/wezterm/wezterm) terminal core behind a small interface. PTY transport, escape parsing and drawing are distinct jobs. Check dependency size, embedding stability, license compatibility with Dawsha's MIT distribution and Unicode configurability before adoption. Use [cosmic-text](https://github.com/pop-os/cosmic-text) for the shaping experiment. Bidirectional layout alone cannot ensure terminal cell alignment.

**Keep one authoritative screen per session.** The supervisor owns PTYs, screen cells, scrollback, modes, dimensions, sequence numbers and recordings. Send only dirty rows to visible panes. Cap queues and scrollback by bytes, coalesce redraws and resnapshot slow readers. Apply backpressure before parsing, never discard raw terminal input to keep up. Limit glyph caches and release hidden surfaces. Preserve logical text separately from visual glyph order. Compare local, replay and remote snapshots against `docs/terminal-rendering.md`, including Unicode 11 widths, split UTF-8, emoji, combining marks, resize, alternate screen, images, keyboard protocols and Arabic with paths and numbers. Keep clipboard and link permissions from `docs/terminal-core-plan.md`.

**Separate window failure from session failure.** Use per-user named pipes on Windows and private Unix sockets elsewhere with OS access controls, peer checks and a per-launch credential. On window death the supervisor launches a replacement with a fresh single-use credential over an inherited private handle, revokes the old connection and rejects stale generations. An independent relaunch requests activation through the user-restricted endpoint without gaining session access. Negotiate protocol version and bounded frames. Use stable project and session IDs, generation and sequence numbers. On reconnect send a snapshot plus later deltas. Deduplicate requests within a generation. Never retry ambiguous input or writes automatically. A supervisor crash ends live PTYs unless independently proven recoverable. Offer saved replay and agent resume, clearly marking interrupted jobs. Use Windows job objects and Unix process groups with explicit shutdown tests, including detached grandchildren. Distinguish hide, window crash, explicit quit and update. After unexpected disconnect allow a bounded reconnect period, warn on recovery and apply the configured keep-running policy. Never terminate an unrelated process by reused PID.

**Native editor is a separate workstream.** Prototype a rope-backed document, incremental syntax parsing, virtualized lines, undo groups and a mapping among byte offsets, UTF-16 positions and displayed clusters. Retain encoding, BOM, line endings and unsaved buffers. Prove IME, Arabic selection, multicursor, diagnostics, large files, external changes and undo after workspace edits. Keep semantic analysis in language servers. Freeze the editor interface only after a real rename across files, merge conflict and crash recovery. Monaco extensions and DOM widgets need individual replacements.

## Delivery order and effort

Ranges are engineering estimates for an experienced Rust desktop team, including tests and integration. They exclude ongoing Electron support, recruiting and external signing delays. Each row ends in a usable demonstration. Continue Electron releases and add a parity test for every new behavior after the freeze.

- 0. Reference build
   Engineer-weeks: 1
   Reuse and exit condition: Pin v1.16.5 (6689dc15), build installers, record the matrix above and create a feature ledger from `src/preload`, `src/shared`, `src/main/missions`, renderer-only commands, CLI, MCP servers, remote routes and tests, including every row of "What changed since the first draft". Every entry gets an owner, fixture, status and acceptance test.
   Files: docs/native/feature-ledger.md
   Files: docs/native/reference-build.md
- 1. Risk prototypes
   Engineer-weeks: 5
   Reuse and exit condition: Two weeks for terminal and reconnect, two for editor and text input, one for packaging, secret round-trip, browser isolation, a companion frame (Pip's vector art and idle animation at a capped frame rate, off under reduced motion) and measurements. Run the first demo. Continue only if representative memory and size gates pass, Arabic and restart tests pass and the editor completes a mixed Arabic/English edit, a real two-file TypeScript rename and undo without changing unrelated bytes. Missing evidence is inconclusive and blocks expansion. Time-box unresolved failures to one two-week retry before reconsidering scope.
   Files: native/prototypes/README.md
   Files: docs/native/risk-prototypes.md
- 2. Native daily driver
   Engineer-weeks: 14–22
   Reuse and exit condition: Port `ptyManager.ts`, `agentLaunch.ts`, `sessionIndex.ts`, `recordings.ts`, settings, agent accounts, status, notifications, layouts, shell integration, search, replay and resume. Add Antigravity (discovery, watcher, usage, quota card), Relay chat (handover, catch-up, one live agent, read-only terminals), the Mini window and tray icon, the companion and the Board design tokens with both accents. Pass a week of real project use, a relay passed across all three agents and the soak suite. Ship an opt-in Windows preview with separate identity.
   Files: native/crates/supervisor/src/lib.rs
   Files: native/crates/terminal/src/lib.rs
- 3. Workspace
   Engineer-weeks: 12–20
   Reuse and exit condition: Port `gitWorkspace.ts`, `worktree*`, checkpoints, agent rules, chat, history, services, schedules, Docker, logs, metrics, DevOps and PR flows, Missions (flow board, planning, agent access, verification gates, merge back) and the Home Board. Preserve Git CLI semantics, checkout boundaries and confirmations. Exercise two worktrees with concurrent agents, a mission with two workers and a failing verification gate, cancellation, dirty files and safe cleanup.
   Files: native/crates/workspace/src/lib.rs
- 4. Files and IDE
   Engineer-weeks: 18–32
   Reuse and exit condition: Replace `src/renderer/files` and Monaco. First deliver Explorer, tabs, splits, search, save, local history, three-way merge and navigation. Then `src/main/lsp`, run profiles, `debug`, `testing`, hot reload and `profiler`. Pass TypeScript, C# and Python project journeys including server crash, test rerun and debugging. Validate .NET trace and heap views.
   Files: native/crates/editor/src/lib.rs
   Files: native/crates/ide/src/lib.rs
- 5. Connected tools
   Engineer-weeks: 15–27
   Reuse and exit condition: Port HTTP (with baselines, Diff and the environment Matrix), scripts, mocks, MCP, database drivers (edit in place, Export, Explain, saved queries), Ask agent, crypto and developer tools (Regex tester, Text diff, converter), browser, previews, diagrams, remote pairing, approvals, CLI and tunnel lifecycle. Cover all tools in the ledger including dependencies, clipboard, shortcuts, themes and notifications. Test offline and clean machines without Node.
   Files: native/crates/tools/src/lib.rs
- 6. Release parity
   Engineer-weeks: 6–12
   Reuse and exit condition: Finish Windows packaging, portable mode, update channels, accessibility, migration and downgrade drills. Require complete ledger, hardware matrix and staged adoption before switching defaults.
   Files: native/packaging/README.md
   Files: docs/native/release-parity.md
- 7. Other platforms (optional)
   Engineer-weeks: 6–10
   Reuse and exit condition: Apple Silicon and Linux parity, only if Dawsha ships there again.
   Files: docs/native/other-platforms.md

**Total 71–119 engineer-weeks for Windows** (milestones 0–6), roughly 16–27 months for one full-time experienced engineer before contingency, plus 6–10 for milestone 7 if macOS and Linux return. The first draft said 62–105 before 1.16.1–1.16.5. Reserve another 25% for toolkit gaps and platform issues. Two engineers can split terminal/supervisor and editor/UI after the contracts stabilize. Milestones 3–5 can overlap after core services exist. Dawsha ships Windows only since 1.16.1, so build Windows from milestone 1 and keep macOS and Linux compiling in CI without release gates until milestone 7. Re-estimate after six weeks using actual progress on the hard prototypes. If only the terminal passes, keep a separately labeled lightweight edition and continue full Dawsha on Electron.

## Dependencies that can erase the savings

- Electron as Node via `process.execPath` in `lsp/servers.ts`, `debug/launchRequests.ts`, `testingIpc.ts` and HTTP MCP launchers
   Replacement and failure policy: Ship a native CLI for Dawsha commands and MCP. Resolve an approved project runtime or offer a pinned optional TypeScript/Node tool package. Test offline import, missing tools, upgrades, paths with spaces and old CLI registrations. No silent global installs.
   Files: native/crates/cli/src/main.rs
- Electron utility processes and JS workers
   Replacement and failure policy: Preserve crash isolation for database operations, language servers, debugger, trace parsing and HTTP scripts. Keep worker count bounded and idle workers disposable. Test script API compatibility in an isolated JS engine with time, memory and capability limits. Disable unsupported scripts explicitly until compatible.
   Files: native/crates/workers/src/lib.rs
- Browser pane, previews and diagrams
   Replacement and failure policy: Prototype a lazy OS webview in an isolated process. Deny app commands to page content. Verify partitioning, cookie cleanup, navigation, picker, downloads, media and permission prompts. Measure runtime installation and closed-pane memory. External browser fallback counts as a feature gap.
   Files: native/crates/webview/src/lib.rs
- Companion art and animations (SVG plus CSS keyframes in `companionArt.ts` and `companion.css`), the generated tray icon
   Replacement and failure policy: Draw Pip with a vector renderer (resvg or the toolkit canvas) from the same shapes, animate with a capped frame rate only while visible, stop under reduced motion, and generate tray icons at each DPI. Measure CPU and memory with Pip on and off; Pip may not break the idle gates.
- Regex tester in a JS Web Worker with a 500 ms limit
   Replacement and failure policy: Rust's `regex` crate runs in linear time but lacks lookaround and backreferences. Use `fancy-regex` in a killable worker with the same time limit, or mark JavaScript-only syntax as a documented gap. Test the presets and catastrophic patterns.
- Agent CLIs: Claude Code, Codex and Antigravity session files, transcripts and usage
   Replacement and failure policy: Port the discovery, watchers and parsers (including `~/.gemini/antigravity-cli` history and transcripts) behind fixtures recorded from real CLIs. Keep the override variables (`DAWSHA_AGY_COMMAND`, `DAWSHA_AGY_HOME`). An agent CLI update must not silently break detection: fail visibly and keep the session running.
- Database, cryptography and remote access
   Replacement and failure policy: Test SQL Server, PostgreSQL, MySQL, SQLite and MongoDB against disposable instances. Preserve read-only enforcement and write confirmation. Verify crypto with known vectors and legacy ciphertext. Follow `docs/remote-control.md` for opt-in pairing, expiry, revocation, read-only defaults and separate input/start permissions.
   Files: native/crates/connectors/src/lib.rs

Preserve checksums, extraction limits and path validation for tool downloads. Require signed manifests for new packages and updates. Keep trust keyed to project and command content, including `.dawsha/run.json`. Re-prompt on change. Validate paths after resolving links and junctions. Treat terminal escapes, repository content, server messages and remote requests as untrusted. Redact diagnostics. Review dependencies, licenses and unsafe code before each release.

## Data safety and rollout

1. Inventory `settingsStore.ts`, `dataFile.ts`, `userDataMigration.ts`, account stores, recordings, local history, HTTP and database state, saved queries (`db/queryStore.ts`, encrypted), Missions plans and runs, relays (`settings.relays` and handover files under `userData/relay/`), Antigravity session tracking, companion state (`settings.companion`: stats, focus timer, quiet hours), Home layouts (version 2) and Mini window settings. Export renderer storage too, including `chat/paneChat.ts`, `http/httpState.ts` and `devops/reviewedComments.ts`. Preserve unknown fields, IDs and timestamps. Define fixture profiles spanning old versions and interrupted saves.
   Files: docs/native/data-inventory.md
2. Keep separate app IDs, data directories, updater feeds and CLI names. Stop legacy writers before snapshot. Import a copy into a staging directory with a versioned manifest, checksums and a migration journal. Verify counts and reopen before atomic promotion. Repeating or interrupting import must be safe.
   Files: native/crates/migrate/src/lib.rs
3. Use a small exporter in the old app while Electron can still decrypt `safeStorage`. Transfer secrets through an authenticated local channel to the new OS store, verify by rereading and never write plaintext exports. Reject insecure Linux fallback. If unavailable, retain the original and list items requiring re-entry. Re-pair remote devices and revalidate trust decisions.
   Files: src/main/nativeExport.ts
   Files: native/crates/migrate/src/secrets.rs
4. Run only one owner for project hooks, watchers with side effects, scheduled jobs, tunnels and active worktrees. Keep these off in preview until explicit handover. Back up and compare user-owned configuration before changing it, including Claude hooks and MCP paths. Never overwrite later user edits.
   Files: docs/native/handover.md
5. Roll back by stopping native jobs, restoring only registrations still owned by the new app and reopening the untouched Electron profile. Project files and Git changes remain real. Export native-only changes separately and disclose what cannot round-trip. Rehearse disk-full, locked key store, corrupted import, interrupted update and downgrade on every OS.
   Files: docs/native/rollback.md
6. Move from internal use to opt-in beta, then 5%, 25% and 100% of eligible consenting installs with at least a week per step. Require at least 100 observed beta sessions per OS for initial screening before default rollout, no unresolved data-loss or security defects, a comparison of crashes per session-hour against matched Electron workloads on each OS and all gates passing. Set an acceptable regression margin and required sample size from baseline rates before beta. Hold each platform until the upper 95% confidence bound on excess crashes is within that margin. Pause on a single confirmed lost session caused by window restart, secret exposure or data corruption. Keep Electron downloads and fixes through two stable native releases.
   Files: docs/native/rollout.md

## First three pull requests

1. **Baseline only.** Add a repeatable release measurement runner under `tests/perf`, sanitized replay fixtures under `tests/fixtures` and the feature ledger. Include `arabicRows.test.ts`, `remoteTerminalState.test.ts`, `ptyManager.test.ts`, `settingsStoreSave.test.ts` and trust tests as reference cases. Prove the comparator catches a deliberate mismatch.
   Files: tests/perf/releaseMeasure.ts
   Files: tests/fixtures/replay/README.md
   Files: docs/native/feature-ledger.md
2. **Terminal slice.** Create a sibling `native/` Cargo workspace with `core`, `supervisor`, `terminal` and `desktop` crates. Start with failing transcript and lifecycle tests. Add a single pane, then the nine-pane run, window crash and remote snapshot comparison. No writes to the legacy profile.
   Files: native/Cargo.toml
   Files: native/crates/core/src/lib.rs
   Files: native/crates/supervisor/src/lib.rs
   Files: native/crates/terminal/src/lib.rs
   Files: native/crates/desktop/src/main.rs
3. **Editor and packaging slice.** Add `native/crates/editor`, the first release installer and clean-machine tests. Publish measured deltas, dependency costs, unresolved gaps and a revised estimate. Decide whether to fund milestone 2.
   Files: native/crates/editor/src/lib.rs
   Files: native/packaging/README.md

For every slice, record behavior in the old app first, fail the equivalent Rust test, implement and compare. Run formatting, Clippy, unit and integration tests, dependency checks and platform smoke tests. Target at least 80% coverage of portable logic. Retain Playwright for Electron and phone journeys, add native accessibility-driven automation and manual keyboard, graphics and screen-reader checks. No production cutover based on screenshots alone.

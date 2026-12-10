# HTTP engine delivery report

Worktree: `dawsha-wt-http-engine`; branch: `feature/http-engine`.

## Delivered

- Every existing `HttpApi` method is implemented and exposed as `window.api.http`,
  with main-frame IPC validation, startup registration and shutdown cleanup.
- Atomic collection/folder/request/environment files, collision-safe slugs, external
  file watching, encrypted current values/cookies/history/trust and capped history.
- Variable precedence, dynamic/path variables, inherited auth/scripts and secret
  masking across results, logs, approvals, snippets, history and response files.
- Direct Node HTTP/TLS, socket timings, redirects, cookies, decompression, uploads,
  GraphQL, timeout/cancellation, disk spill, supported auth and OAuth refresh.
- Restricted worker/VM scripts, imported-collection trust, parent-mediated requests,
  five-second budgets, cancellation and scope updates preserving concurrent edits.
- Requested import formats, Postman export, five snippet languages, data runners,
  loopback mocks and WebSocket connect/send/close events.
- Verified CLI commands, per-pane limits, approval policy/timeouts, seven stdio MCP
  tools, Claude/Codex/Gemini registration, HTTP settings and Dawsha skill guidance.

See [engine documentation](../http-engine.md) for module boundaries and operating
details. Independent TypeScript/security review found no remaining critical or high
issues after the regression fixes. No dependencies were installed.

## Partial or deferred

- NTLM and system-proxy routing explicitly report unsupported. No additional
  dependency was introduced. Digest WebSocket handshakes remain unsupported.
- Authorization-code OAuth exchanges require `oauth_code` and `oauth_redirect_uri`
  variables after authorization; browser callback capture has no supplied contract.
- Script assertions implement a Chai-style subset; script-created upload paths are
  prohibited to preserve sandbox isolation.
- OpenAPI YAML has no declared parser. Complex/external OpenAPI schemas and advanced
  Bruno syntax remain best effort. Folder imports do include all `.bru` requests.
- Generated snippets do not implement other languages' OAuth refresh, digest
  negotiation or AWS signing flows.
- Encrypted machine state has a tabs slot; the supplied `HttpApi` has no methods to
  save/restore renderer tabs. That connection requires a later additive contract.
- The local self-signed TLS test is skipped: no certificate fixture/generator exists
  in the repository. Renderer Playwright journeys were not run in this engine-only
  worktree; they depend on the parallel UI implementation.

## Contract and scope

No changes to `src/shared/http/types.ts` or `api.ts`. No renderer source, package
manifest/lockfile, version or changelog changes. The existing untracked
`.codex-prompt.md` was preserved.

## Verification

- Final HTTP suite: **100 passed, 1 skipped**, across 13 files.
- Final full unit suite with four workers: **4,492 passed, 8 skipped**, with one
  known-flaky `quitWatchdog` failure. Its isolated rerun passed **4/4**. Every test
  therefore passed across the full run plus the authorized isolated rerun.
- The first unrestricted full run also exposed load-related failures in
  `codeNavExtras`, `codeNavPackaged`, `codeNavProcesses`, `codeNavServers` and
  `staleCallers`; all six process/navigation files passed in isolation (**32/32**),
  and only `quitWatchdog` failed in the final bounded-worker full run.
- `npx tsc --noEmit -p tsconfig.json`: passed.
- `npx electron-vite build`: passed (existing bundle-size/import warnings).
- `git diff --check a49c396..HEAD`: passed.
- No `lint` script is defined. No coverage provider is configured, so a coverage
  percentage was not measured. No Playwright UI suite was run.

## Implementation commits (oldest first)

All commits end with `Co-Authored-By: Codex <noreply@openai.com>`.

| Commit | Subject |
| --- | --- |
| `64b0eb2` | feat: persist HTTP workspaces with encrypted machine state |
| `d4f8914` | feat: add HTTP agent approval policy and settings |
| `76b1845` | feat: add HTTP collection runner and loopback mocks |
| `cb09b7a` | feat: add HTTP import export and code snippet formats |
| `4828214` | feat: resolve HTTP variables and mask secret credentials |
| `74aecb0` | feat: add timed HTTP transport with auth and streaming responses |
| `046339c` | fix: extract HTTP import credentials across body types |
| `35a1206` | feat: expose verified HTTP agent commands through CLI |
| `93e92c5` | feat: register HTTP MCP tools for Dawsha agent panes |
| `b78a9a2` | feat: isolate HTTP scripts in a restricted worker sandbox |
| `ace6138` | refactor: split HTTP transport into focused exchange stages |
| `585f649` | test: verify HTTP MCP authentication and response caps |
| `6b14ccc` | fix: mask HTTP agent values before JSON serialization |
| `f4d326c` | fix: bound and cancel HTTP scripts and mask encoded secrets |
| `a98919d` | fix: preserve imported HTTP secret scope values |
| `ded80a9` | feat: compose HTTP services with secure scripts and approvals |
| `798e4f7` | feat: expose the HTTP contract through authenticated IPC |
| `75a4799` | feat: register HTTP engine and agent lifecycle in main |
| `93e5ac3` | fix: keep HTTP approval settings out of portable exports |
| `c6d3d4d` | fix: preserve HTTP identifiers and imported request credentials |
| `eeb0896` | fix: align HTTP response file redaction with secret masking |
| `bbdc627` | refactor: keep HTTP credential protection focused |
| `f9d1074` | fix: stream HTTP file redaction without per-byte scans |
| `a750d2f` | fix: keep credentials in saved HTTP examples out of project files |
| `a516888` | fix: settle HTTP exchanges and preserve concurrent variable edits |
| `dab633d` | docs: describe HTTP engine boundaries and supported limits |
| `b11dc8c` | fix: preserve disabled cookie jars and validate OAuth token fields |

This delivery report is recorded by the final documentation commit.

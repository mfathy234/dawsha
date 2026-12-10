# HTTP engine implementation plan

Goal: implement the approved HTTP workspace contract without renderer changes or new dependencies.

Spec: `docs/plans/2026-12-10-http-workspace-design.md` and `src/shared/http/{types,api}.ts`.

Architecture: main owns filesystem persistence, encrypted machine state, network access, script workers, approvals and lifecycle. Pure conversion, variable and policy logic lives in shared/http. The service implements HttpApi, with authenticated IPC and the existing verified CLI bridge as adapters.

Constraints: only this worktree; no renderer, version, changelog, dependency or contract edits unless unavoidable. Atomic writes; never persist secret plaintext in project files. Commits use conventional subjects and the requested co-author trailer.

## Tasks and verification

1. Storage and service foundation (root): add failing storage/secret/layout/CRUD tests, implement slug-safe atomic storage and machine state, watch external edits. Commit after focused tests.
2. Transport and scripts (transport owner): add failing local-server and sandbox tests; implement node HTTP/TLS, timings, bodies, auth, cookies, caps, cancellation, worker sandbox and variables. Keep transport independent of Electron/store. Commit focused deliverables.
3. Converters (formats owner): add failing round-trip/import/snippet tests; implement curl, Postman, OpenAPI, dothttp and other best-effort import formats. Return imported secrets separately for machine storage. Commit focused deliverables.
4. Agent adapter (agents owner): add failing policy/CLI tests, implement verified caller bridge, approvals, CLI commands and MCP config/tool adapter, settings and skill guidance. Depend on HttpApi through an injected interface. Commit focused deliverables.
5. Service composition (root): runner/data parser, local mocks, WebSocket, import secret migration, OAuth and authenticated IPC/preload; implement every HttpApi method. Add focused service/runner/mock tests and commits.
6. Review and verification: independent TypeScript/security review, fix issues; run all unit tests, typecheck, lint if defined. Inspect final diff and commits, document limitations honestly.

## Review focus

- Imported credentials and echoed responses must not leak through files, logs, snippets or agent envelopes.
- Symlinks, slug collisions and malformed trees must not escape or erase unrelated workspace data.
- Redirects must drop cross-origin credentials and obey cancellation/timeouts.
- Script descendants and pm.sendRequest must preserve agent approval, timeout and trust boundaries.
- Agent runner/mock access must obey the same access policy and verified project identity.

## Completion

All six implementation/review tasks have been executed. Exact test evidence,
deferred capabilities, scope checks and the commit list are recorded in
[the delivery report](2026-12-10-http-engine-verification.md).

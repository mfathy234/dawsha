# HTTP engine

The approved [workspace design](plans/2026-12-10-http-workspace-design.md) and
`src/shared/http/types.ts` / `api.ts` define the public contract. The engine implements
every existing `HttpApi` method without changing those two files. Renderer code calls
`window.api.http`; only the app window's main frame may invoke its IPC handlers.

## Main boundaries

| Module | Responsibility |
| --- | --- |
| `src/main/http/runtime.ts` | Startup, native file/trust dialogs, settings and MCP lifecycle |
| `storage.ts`, `files.ts`, `secrets.ts` | Atomic project files, encrypted machine state, credential extraction |
| `service.ts`, `exchange.ts` | Scripts, resolution, effective-method approvals, OAuth, masked results and history |
| `transport.ts`, `transportBody.ts`, `body.ts`, `auth.ts`, `cookies.ts` | Direct Node HTTP/TLS, socket timing, redirects, streams, auth and uploads |
| `scripts.ts`, `scriptsRuntime.ts` | Fresh VM in a worker, serialized messages, five-second execution budget |
| `runner.ts`, `mocks.ts`, `tools.ts` | Data runs, loopback mocks, import/export, snippets and WebSockets |
| `agentBridge.ts`, `approval.ts`, `mcpRegistration.ts` | Verified pane commands, approvals and existing MCP config writers |
| `src/shared/http/` | Contract, variables, conversion formats, snippets, data parsing and approval policy |

## Storage and credentials

Projects use `.dawsha/http`; personal requests use app data. Collection/folder/request
slugs include an identity hash so duplicate names and reserved names cannot collide.
Shared files contain variable references and blank secret shared values. Current
values are not written into shared files.

`<appData>/http/<project-hash>/current.json` encrypts the entire machine-state payload
with Electron `safeStorage`, including current values, active environment, cookies,
capped history, collection trust, mock configuration and a reserved tabs array.
There is no plaintext credential-storage fallback. Symbolic links are refused along
managed file paths; writes use a temporary file followed by rename.

Pasted curl credentials get unique personal machine references because `parseCurl`
has no project argument. They resolve for project sends and snippets, without copying
plaintext into that project. Imported credential globals are separately namespaced;
environment values retain their own scope, even when several environments use the
same variable name.

Imported scripts are skipped until a person accepts the native trust prompt for that
collection. Agents cannot accept it. Trust is local to this machine. Scripts receive
no host callbacks or Node objects across the VM boundary. Their network calls return
through the engine with the original caller, approvals and cancellation. File upload
paths cannot be introduced or changed by scripts.

Results, logs, history, approvals, WebSocket messages and default snippets mask known
secrets, including encoded forms and cookie values. Capped/binary response files are
redacted as streams, deleted after failed exchanges, and removed on clear-history or
shutdown. Agents never receive response-file paths. The person's explicit secret
reveal and include-secrets snippet actions are the exceptions.

## Agents

`dawsha http list|envs|run|send|last|runner|mock` uses the existing CLI pipe and verified
pane credentials. The effective HTTP method is approved after pre-request scripts;
GraphQL is treated as POST. Child requests and OAuth token requests retain caller
identity. Pending approvals expire as denied after 120 seconds.

`build/dawsha-cli.cjs --http-mcp` provides seven stdio tools through the same pipe. The
server is never written to the person's own Claude, Codex or Gemini config. Dawsha gives
it only to agent terminals it starts, while agent access is not Off: Claude gets
`--mcp-config=<app data>/http-mcp/<pane>-claude.json`, Codex gets `-c mcp_servers.dawsha-http.*`
overrides, and Gemini gets `GEMINI_CLI_SYSTEM_SETTINGS_PATH` pointing at a per-pane file
(an existing value is merged, not replaced). Pane credentials are inherited from the
terminal environment, never stored in those files. Crew members started without their
usual MCP servers do not get it. Turning access Off removes the per-pane files, and new
terminals no longer get the server. A one-time migration removes a `dawsha-http` entry
whose args include `--http-mcp` from the user-level configs an earlier build wrote.
Offscreen test launches skip the migration. Portable settings exports omit HTTP
permissions and trust.

## Window-facing additions

`loadTabs`/`saveTabs` keep each workspace's open request tabs in the encrypted machine
state. `historyResponse` returns the masked response stored with a history entry (body
capped at 32,000 characters, the latest 100 calls; a runner with `saveResponses: false`
keeps none). `saveFile` shows the native save dialog in main and writes there, from text
or from a response file main created; the window never names a path. A person's send may
carry `caller.paneId`, so history filters by pane for people and agents. `deleteMock`
stops and forgets a mock; creating one is `saveMock` with a new id.

## Deliberate limits

- NTLM and system-proxy routing return explicit unsupported failures. No dependency
  was installed. Digest WebSocket handshakes are also unsupported; other supported
  header-based WebSocket auth uses the existing `ws` dependency.
- OAuth supports client credentials, password and refresh grants. Authorization-code
  exchange requires `oauth_code` and `oauth_redirect_uri` variables after the provider
  authorization step; the contract has no browser redirect/callback API. Refresh
  tokens use the secret `<tokenVariable>_refresh_token`; expiration is machine-only.
- Postman scripts have a Chai-style assertion subset, rather than the complete Chai
  library. Script-created filesystem uploads are intentionally prohibited.
- OpenAPI/Swagger imports accept JSON. No YAML parser is declared in `package.json`.
  Complex composed/external schema references and advanced Bruno constructs are best
  effort. Bruno folder imports include every `.bru` request.
- Snippets generate request setup; they do not reproduce OAuth refresh, AWS signing
  or digest negotiation in other programming languages.
- A self-signed localhost TLS test is explicitly skipped because the repository has
  no certificate fixture/generator. The engine's local TLS policy is implemented.

HTTP unit/integration coverage lives in `tests/unit/http*.test.ts`. The renderer and
its Playwright journeys belong to the parallel UI work and were not modified here.

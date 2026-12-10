# HTTP workspace (Postman in Dawsha): design

Date: 2026-12-10 · Branch: `feature/http-workspace` · Target: 1.14.0
Mockup (the owner approved this direction): `docs/mockups/http-workspace.html`
Contract: `src/shared/http/types.ts`, which is the source of truth. Change it only together with both sides.

## Placement (the owner's decision)

1. **A top-level `HTTP` tab after Skills** (`View` gains `'http'`). This is the full workspace, and it works with no agent at all.
2. **An `HTTP` tab in the session side panel, after Chat** (`SidePanelTab` gains `'http'`). It shows:
   - the calls this session's pane made, by the person or the agent (history filtered by `paneId`);
   - a quick request bar, which accepts a URL, a pasted curl or a saved request's name;
   - the agent approval card;
   - "Open in HTTP", which opens the call as a tab in the full workspace.

   The tab's badge counts pending approvals.

## Scope (port as much of Postman as fits)

- **Workspace:**
  - collections with nested folders;
  - request tabs, with an unsaved mark, Ctrl+T, Ctrl+W and Ctrl+S;
  - a search over saved requests and history, showing who sent each call;
  - an environment picker (Ctrl+E) with a quick look;
  - a layout toggle: response below or beside.
- **Request:**
  - **Params:** query and `:path` variables, plus bulk edit.
  - **Authorization:** inherit from the folder or collection, none, bearer, basic, API key, OAuth 2.0 (client credentials, password, authorization code, refresh, with "Get new access token" and automatic refresh), digest, AWS SigV4, NTLM. NTLM may ship as "later" if no maintained library fits.
  - **Headers:** the user's headers, plus a read-only list of the headers Dawsha adds.
  - **Body:** none, form-data (with files), urlencoded, raw (JSON/text/XML/HTML/JS), binary, GraphQL (query and variables).
  - **Scripts:** pre-request and post-response.
  - **Settings:** SSL, redirects, timeout, cookie jar, URL encoding, proxy.
- **Request kinds:** HTTP, GraphQL and WebSocket (connect, send, a message log). gRPC is listed as "later".
- **Response:**
  - status, time with a breakdown, and size;
  - Body as Pretty (foldable JSON), Raw or Preview (sandboxed HTML), with search;
  - Cookies, Headers, Test results and Timing;
  - Save as example, copy, and save the body to a file;
  - bodies over the cap go to a file.
- **Tools:**
  - a code snippet drawer: cURL, fetch, C# HttpClient, Python requests, raw HTTP. Secrets are masked unless "Include secrets" is ticked.
  - a console of every exchange, including script logs;
  - shortcuts;
  - import: Postman collection v2.0/v2.1, environment, data dump, curl, OpenAPI 3/Swagger 2, `.http`/`.rest`, Insomnia, Bruno, HAR;
  - export as a Postman v2.1 collection.
- **Environments:** globals, environments and collection variables, with a per-variable type (default or secret). Each variable has a **shared value**, which goes in git, and a **current value**, which stays on this machine. Precedence: local (script) > data row > environment > collection > globals. `{{$guid}}`, `{{$timestamp}}`, `{{$randomInt}}` and `{{$isoTimestamp}}` are built in.
- **Runner:** a folder or a collection, in order (reorderable, with untick), with iterations, a delay and a CSV/JSON data file, plus stop on failure and keep variables. It shows a live progress table and a summary, can export results as JSON, and is available from the command line as `dawsha http run`.
- **Mock servers:** serve a collection's saved examples on a local port (default 4010) with a delay. Routes match on method and path (with `:vars`), plus each example's optional match rule. Unmatched requests get a 404 that includes a hint. There's a live hit log, "Use as environment" (makes an env with `baseUrl`), and start/stop.
- **Scripts:** Postman's `pm.*` API, enough for real collections to run as they are:
  - `pm.test` and `pm.expect` (chai-style);
  - `pm.response` (json, text, code, status, headers, responseTime, `to.have.status`);
  - `pm.request`;
  - `pm.environment`, `pm.collectionVariables`, `pm.globals` and `pm.variables` (get/set/unset);
  - `pm.sendRequest`, `pm.info`, `console.*`.

## Storage

Collections live in git, so a team and the agents can read and edit them:

```
<project>/.dawsha/http/
  <collection-slug>/
    collection.json        # name, auth, scripts, variables, docs, order, folders
    <folder-slug>/...      # one folder per Folder, holding its requests
    <request-slug>.json    # one file per HttpRequest (examples inline)
  environments/
    <env-slug>.json        # name + variables with SHARED values only; secrets are listed with sharedValue ''
  globals.json
```

- **Kept on this machine only,** in app data: `http/<project-hash>/current.json` holds current values. Secret values are encrypted with Electron `safeStorage`. The file also stores the active environment, cookies, history (capped at `historyLimit`) and open tabs.
- **With no project:** a personal workspace in app data, laid out the same way.
- **Writing files:** write to a temporary file, then rename, and never write a secret value into the project. Watch `.dawsha/http` for outside edits; when a git pull or an agent changes a file, reload it.

## Engine (main process)

- **Sending:** use `undici` (already a Node built-in via fetch; use the `undici` package for timing and dispatcher control).
  - Timing comes from diagnostics channels or socket events.
  - SSL `auto` means no certificate check for localhost, 127.0.0.1 and ::1, and a check everywhere else.
  - Cancel through an AbortController.
  - Cap the body at `bodyCapBytes`.
  - Decompress gzip, deflate and br.
  - Keep a cookie jar per workspace.
- **Variables:** a resolver over the precedence above. Secrets are resolved only inside main. Anything leaving main (`sent`, history, console, snippets, agent replies) is masked unless the person asks to reveal it.
- **Scripts:** run pm.* scripts in a `utilityProcess` with a fresh `vm` context:
  - no `require`, no filesystem, no network except `pm.sendRequest` (which goes back through the engine);
  - a 5-second CPU timeout per script;
  - scripts from imported collections run only after the person trusts that collection once (Postman-style "this collection has scripts" prompt).
- **Runner and mocks:** run in main as well.
  - A mock server is an `http.createServer` bound to 127.0.0.1 only.
- **IPC:** add `http:*` channels for:
  - workspace load and save;
  - collection, folder, request and environment create, update, delete and move;
  - send and cancel; history; cookies;
  - import and export; code snippets;
  - runner start, stop and progress events;
  - mock start, stop and hit events;
  - approvals (list, answer, and an event for each new one);
  - WebSocket connect, send and close, with message events.

  Follow the existing `src/shared/ipc.ts`, `src/preload` and `src/shared/api.ts` patterns.

## Agents

- **The `dawsha http` CLI commands,** through the existing CLI and pane identity (`AgentCaller`):
  - `list` (collections, folders and requests by path);
  - `envs`;
  - `run "<Collection>/<Folder>/<Request>" [--env name] [--var k=v]...`;
  - `send <curl or METHOD URL> [--env name] [--header ...] [--data ...]`;
  - `last [n]`;
  - `runner "<Collection>/<Folder>" [--env] [--iterations] [--data file]`;
  - `mock start|stop|list`.

  Replies are JSON envelopes like agent control's, with bodies truncated to about 20 KB and secrets masked.
- **An MCP server, `dawsha-http`** (stdio), which wraps the same service:
  - Tools: `http_list`, `http_envs`, `http_run_request`, `http_send`, `http_last_response`, `http_run_collection`, `http_mock`.
  - Register it for Claude, Codex and Gemini the way the existing MCP manager writes configs. Do it only while `agentAccess !== 'off'`, and unregister it when access is turned off.
- **Approval:** follows `agentAccess` (default `ask-writes`).
  - With `ask-writes`, GET, HEAD and OPTIONS go through. Other methods create an `HttpApproval` shown in that pane's HTTP side panel, with a toast when the panel is closed.
  - Allow, Deny and "Always on <env>" are offered. "Always on <env>" adds the environment to `trustedWriteEnvironments`.
  - A request times out as `denied` after 120 s, matching agent control's `APPROVAL_TIMEOUT_MS`.
  - An agent can never read a secret value or change environments or settings.
- **Settings > HTTP:**
  - agent access (Off / Ask for writes / Ask for every request / Never ask);
  - trusted environments;
  - history size; body cap;
  - clear history; clear cookies.

## UI rules (taste)

- Use the existing tokens in `styles.css :root` and the `h()` helper (no React).
- Follow the mockup one to one: `docs/mockups/http-workspace.html` and its shots in `docs/mockups/shots-http/` in the main repo.
- Don't use coloured edge bars, pills, decorative dots, caps labels or border boxes. Method colours: GET green, POST blue, PUT/PATCH amber, DELETE red.
- Light theme and RTL (Arabic) must work. Keep text selectable in the response.
- Every destructive action (delete a collection, folder, request or environment; clear history; clear cookies) uses the shared confirm dialog and names the item, both in the message and on the button.

## Tests

- **Unit:**
  - curl parse and generate (round trip);
  - variable resolution and precedence, plus masking;
  - the Postman v2.1 import/export round trip;
  - OpenAPI import;
  - `.http` import;
  - the storage layout (no secret ever reaches the project folder);
  - the approval policy matrix;
  - the pm.* sandbox (tests, variables, timeout, no require);
  - the runner with a data file;
  - mock route matching;
  - the code snippet generators.
- **Integration:** send against a local `http.createServer` (status, timing, redirects, cookies, gzip, self-signed TLS on localhost, timeout, cancel).
- **E2E (Playwright, the existing harness):**
  - open the HTTP tab, paste a curl, send to a local test server, see 200 and the JSON;
  - save to a collection; switch the environment;
  - an agent pane's `dawsha http run` of a POST shows the approval in the side panel; Allow delivers the response.
- **Before a release PR,** run the full e2e suite locally (lesson from 1.13.0).

## Also in this release

- `105ea9f` fix: guard hidden panes after the GPU drops a terminal's WebGL context. This was the window pegged at a full core, and the freeze reported on 2026-12-10.

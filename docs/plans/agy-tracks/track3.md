You are implementing Track 3 (Closed-Loop "Ask / Debug with Agent" Across Services/Live HTTP, Databases & Profiler) for Dawsha 1.16.4.

CRITICAL WORKSPACE RULES:
- Work ONLY inside `C:\Users\tuy_2\Desktop\Work\dawsha-1164`. Every file path you read/edit/write MUST start with `C:\Users\tuy_2\Desktop\Work\dawsha-1164\`. Any `run_command` MUST start with `cd C:\Users\tuy_2\Desktop\Work\dawsha-1164;`.
- Do NOT edit `src/preload/index.ts`, `src/shared/ipc.ts`, `src/main/ipc.ts`, `src/renderer/services/dbDoc.ts`, `src/renderer/services/dbTableDoc.ts`, `src/renderer/services/dbQueryDoc.ts`, `src/renderer/services/servicesDatabase.css`, `src/renderer/http/responsePane.ts`, `package.json`, or `CHANGELOG.md`. (Other subagents own those files.)
- Read `src/renderer/files/filesActions.ts` (`insertIntoSession`), `src/renderer/components/contextMenu.ts`, `src/renderer/derive.ts`, and `src/shared/maskSecrets.ts` first so you reuse Dawsha's exact session-insertion and secret-masking utilities!

OWNED FILES ONLY:
- `src/shared/agentHandoff.ts` (new)
- `src/renderer/agentSendPicker.ts` (new)
- `src/renderer/services/serviceFeed.ts`
- `src/renderer/services/servicesView.ts`
- `src/renderer/services/databasesTab.ts`
- `src/renderer/services/dbExplorer.ts`
- `src/renderer/files/profiler/profilerPane.ts`
- `src/renderer/files/profiler/hotView.ts`
- `src/renderer/files/profiler/heapView.ts`
- `tests/unit/agentHandoff.test.ts` (new)

REQUIREMENTS:
1. **Pure Prompt Builders with Secret Redaction (`src/shared/agentHandoff.ts`):**
   - `formatServiceDebugPrompt(...)`: takes service/port/container name, project-relative info, optional live HTTP request (`method`, `path`, `status`, `ms`), and bounded log tail lines (last ~40 lines), masks secrets using Dawsha's masking rules, and produces a clear, concise debug prompt ready for the user to press Enter.
   - `formatDbSchemaPrompt(...)`: takes engine, database/schema/table name, columns (`name`, `type`, `nullable`, `primary`), optional sample error/SQL, and produces a clear schema-aware prompt.
   - `formatProfilerPrompt(...)`: supports CPU hotspots (top frames with self/total % and source hints) and GC heap diff growth (top growing types, size delta, count delta), producing a focused performance optimization prompt.
2. **Reusable Session Picker (`src/renderer/agentSendPicker.ts`):**
   - Inspect live panes via `derivePanes(store.state)` (filtering optionally by project folder if known, falling back to all open panes), and if 1 matching session exists, insert into its prompt (`insertIntoSession(paneId, text)` or `sendPaneText`/focus) + toast; if multiple exist, open Dawsha's `openContextMenu` near the button to pick a session (or offer "New Claude session" / "New Codex session" when none are open!). Check `filesActions.ts` to see how `insertIntoSession` works and reuse it cleanly.
3. **Wire UI Entry Points:**
   - **Services (`serviceFeed.ts` & `servicesView.ts`):**
     - Add a **Send to agent** button in the Logs header (`serviceFeed.ts` / `servicesView.ts`) that sends the currently filtered error/warning log tail (or selected live HTTP request rows) using `agentSendPicker`.
     - On live ASP.NET HTTP request rows (especially 4xx/5xx or any clicked row), add a compact **Debug** / **Ask agent** action button.
   - **Databases (`databasesTab.ts` & `dbExplorer.ts`):**
     - Add **Ask agent** button in `DatabasesTab.toolbar` (enabled when a table or connection is selected) and in `dbExplorer.ts` table actions/menu that fetches the selected table's columns from `dbState.columns(...)` and sends `formatDbSchemaPrompt` to a session.
   - **Profiler (`profilerPane.ts`, `hotView.ts`, `heapView.ts`):**
     - Add an **Ask agent** button in the Profiler stage header (or on the Hot spots / Heap diff views) that packages the currently loaded hot spots or heap diff into `formatProfilerPrompt` and hands it to `agentSendPicker`.
4. **Tests:**
   - Write comprehensive unit tests in `tests/unit/agentHandoff.test.ts` verifying prompt formatting, line/size caps, and secret redaction across all three handoff builders.
   - Run `npx vitest run tests/unit/agentHandoff.test.ts` and check for errors.

Return a concise summary of changes and test results.
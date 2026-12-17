You are implementing Track 2 (Databases Workspace Power-Ups: Multi-Format Export, Execution Plan `EXPLAIN`, and Saved Queries) for Dawsha 1.16.4.

CRITICAL WORKSPACE RULES:
- Work ONLY inside `C:\Users\tuy_2\Desktop\Work\dawsha-1164`. Every file path you read/edit/write MUST start with `C:\Users\tuy_2\Desktop\Work\dawsha-1164\`. Any `run_command` MUST start with `cd C:\Users\tuy_2\Desktop\Work\dawsha-1164;`.
- Do NOT edit `src/preload/index.ts`, `src/shared/ipc.ts`, `src/main/ipc.ts`, `src/renderer/services/databasesTab.ts`, `src/renderer/services/dbExplorer.ts`, `package.json`, or `CHANGELOG.md`. (Other subagents own `databasesTab.ts` and `dbExplorer.ts`.)
- Report any new `IPC` channels and `preload/index.ts` `db` bridge methods in your final message so the integrator wires `src/shared/ipc.ts` & `src/preload/index.ts`.

OWNED FILES ONLY:
- `src/shared/dbExport.ts` (new)
- `src/shared/dbConnections.ts`
- `src/shared/dbApi.ts`
- `src/main/db/queryStore.ts` (new)
- `src/main/db/protocol.ts`
- `src/main/db/host.ts`
- `src/main/db/dbService.ts`
- `src/main/db/pgClient.ts`
- `src/main/db/mysqlClient.ts`
- `src/main/db/sqliteClient.ts`
- `src/main/db/mssqlClient.ts`
- `src/main/dbIpc.ts`
- `src/renderer/services/dbDoc.ts`
- `src/renderer/services/dbTableDoc.ts`
- `src/renderer/services/dbQueryDoc.ts`
- `src/renderer/services/servicesDatabase.css`
- `tests/unit/dbExport.test.ts` (new)
- `tests/unit/dbExplainAndSaved.test.ts` (new)

REQUIREMENTS:
1. **Multi-Format Export (`src/shared/dbExport.ts` + `dbDoc.ts` + `dbTableDoc.ts` + `dbQueryDoc.ts`):**
   - Implement pure formatters in `src/shared/dbExport.ts`:
     - `formatCsv(columns, rows)` (RFC 4180 escaping)
     - `formatJson(columns, rows)` (pretty JSON array of row objects, preserving nulls/booleans/numbers)
     - `formatMarkdownTable(columns, rows)` (escaped pipes/newlines)
     - `formatSqlInserts(tableName, columns, rows, engine)` (proper identifier & string quoting, NULL handling, batched/per-row INSERT statements)
   - Replace/upgrade the single `copyCsvButton` in `dbDoc.ts` (or keep it + add an **Export…** menu button in `dbTableDoc.ts` & `dbQueryDoc.ts`) allowing the user to **Copy as CSV / JSON / Markdown / SQL INSERT** or **Save to file…** (using a safe main-process save dialog handler `db:export-file` or `api.db.exportFile`).
2. **Execution Plan (`EXPLAIN`) in `QueryDoc`:**
   - Add `explainSql(engine, sql)` in `src/shared/dbConnections.ts` and `explain` execution support across `pgClient.ts` (`EXPLAIN (FORMAT TEXT) ...` / safe non-ANALYZE by default so writes never execute!), `mysqlClient.ts` (`EXPLAIN ...`), `sqliteClient.ts` (`EXPLAIN QUERY PLAN ...`), and `mssqlClient.ts` (`SET SHOWPLAN_TEXT ON` / `OFF` in a safe read-only flow), wired through `host.ts`, `protocol.ts`, `dbService.ts`, `dbIpc.ts`, and `dbApi.ts` (`explain(id, sql, database)`).
   - Guard against multi-statement or destructive queries (only explain a single `SELECT` / `WITH` / CTE statement unless read-safe).
   - Add an **Explain** button in `QueryDoc` toolbar that runs the plan and renders the formatted plan cleanly in the results/plan area.
3. **Saved Queries per Connection (`src/main/db/queryStore.ts` + `dbIpc.ts` + `QueryDoc`):**
   - Store named saved queries per connection ID in `userData/db-saved-queries.json` (atomic writes, bounded count/size).
   - Expose `savedList(id)`, `savedSave(id, name, sql, idToUpdate?)`, `savedRemove(id, queryId)` in `dbApi.ts` / `dbIpc.ts`.
   - Add a **Saved** menu/popover button in `QueryDoc` to save the current query under a name (using Dawsha's `promptDialog`), load a saved query into the editor, or delete one.
4. **Tests:**
   - Write unit tests in `tests/unit/dbExport.test.ts` and `tests/unit/dbExplainAndSaved.test.ts`.
   - Run `npx vitest run tests/unit/dbExport.test.ts tests/unit/dbExplainAndSaved.test.ts tests/unit/dbService.test.ts tests/unit/dbConnections.test.ts` and verify all pass.

Return a concise summary of changes, test results, and the exact `IPC` + `preload/index.ts` `db` entries needed.
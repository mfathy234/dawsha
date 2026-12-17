You are implementing Track 4 (HTTP Workspace Power-Ups: Response Baseline Diff & Environment Matrix) for Dawsha 1.16.4.

CRITICAL WORKSPACE RULES:
- Work ONLY inside `C:\Users\tuy_2\Desktop\Work\dawsha-1164`. Every file path you read/edit/write MUST start with `C:\Users\tuy_2\Desktop\Work\dawsha-1164\`. Any `run_command` MUST start with `cd C:\Users\tuy_2\Desktop\Work\dawsha-1164;`.
- Do NOT edit `src/preload/index.ts`, `src/shared/ipc.ts`, `src/main/ipc.ts`, `package.json`, or `CHANGELOG.md`.
- Read `src/renderer/http/responsePane.ts`, `src/renderer/http/envPage.ts`, `src/renderer/http/httpState.ts`, `src/renderer/http/http.css`, and `src/shared/lineDiff.ts` first so you reuse existing diffing/UI helpers and match `hx-*` styling!

OWNED FILES ONLY:
- `src/shared/http/diff.ts` (new)
- `src/renderer/http/responseDiffView.ts` (new)
- `src/renderer/http/envMatrixView.ts` (new)
- `src/renderer/http/responsePane.ts`
- `src/renderer/http/envPage.ts`
- `src/renderer/http/httpState.ts`
- `src/renderer/http/http.css`
- `tests/unit/httpResponseDiff.test.ts` (new)
- `tests/unit/httpEnvMatrix.test.ts` (new)

REQUIREMENTS:
1. **Pure Diff & Matrix Logic (`src/shared/http/diff.ts`):**
   - `diffHttpResponses(baseline, current)`: computes status change (`200 → 500`), timing delta (`+42 ms` / `-18 ms`), byte size delta, added/removed/changed headers, and pretty-formatted JSON/text body line diff (reusing `src/shared/lineDiff.ts` if appropriate, with sensible truncation for huge bodies).
   - `buildEnvMatrix(globals, environments)`: takes `Workspace['globals']` and `Workspace['environments']`, produces sorted unique variable keys across all environments, and for each key reports per-environment status (`present`, `empty`, `missing`, `disabled`, `secret`, masked preview when secret, and whether values differ across environments).
2. **Pin Baseline & Compare in Response Pane (`httpState.ts`, `responsePane.ts`, `responseDiffView.ts`):**
   - Store pinned baseline responses per tab ID in `httpState.ts` (e.g. `baselines: Record<string, HttpResponse>`).
   - In `responsePane.ts` `doneView`, add a **Pin baseline** button (or **Pinned** toggle + clear) and when a baseline is pinned for the active tab, add a **Diff** response tab (`'diff'` in `ResTab`) showing a badge when status/body changed!
   - Render `responseDiffView.ts`: summary strip (status delta, duration delta, size delta, changed header count) + header diff table + body line diff with added/removed highlighting and a "Show unchanged / changes only" filter.
3. **Environment Matrix View (`envPage.ts`, `envMatrixView.ts`, `http.css`):**
   - In `envPage.ts`, add a mode switch (**Editor** | **Matrix**) in the Environments header.
   - In `envMatrixView.ts`, render the cross-environment variable comparison grid highlighting missing variables, empty values, disabled overrides, and secret variables (never revealing secret plaintext in the matrix!). Include a filter (`All keys` / `Missing or differing only` + text search).
4. **Tests:**
   - Write unit tests in `tests/unit/httpResponseDiff.test.ts` and `tests/unit/httpEnvMatrix.test.ts`.
   - Run `npx vitest run tests/unit/httpResponseDiff.test.ts tests/unit/httpEnvMatrix.test.ts tests/unit/httpVariables.test.ts`.

Return a concise summary of changes and test results.
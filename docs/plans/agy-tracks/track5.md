You are implementing Track 5 (Tools Suite Expansion: Regex Tester, Text Diff & Dev Converter) for Dawsha 1.16.4.

CRITICAL WORKSPACE RULES:
- Work ONLY inside `C:\Users\tuy_2\Desktop\Work\dawsha-1164`. Every file path you read/edit/write MUST start with `C:\Users\tuy_2\Desktop\Work\dawsha-1164\`. Any `run_command` MUST start with `cd C:\Users\tuy_2\Desktop\Work\dawsha-1164;`.
- Do NOT edit `src/preload/index.ts`, `src/shared/ipc.ts`, `src/main/ipc.ts`, `package.json`, or `CHANGELOG.md`.
- Read `src/renderer/components/toolsView.ts`, `src/renderer/http/jwtPage.ts`, `src/renderer/http/jsonPage.ts`, `src/renderer/http/toolPages.css`, `src/renderer/commands/builtin.ts`, and `src/shared/lineDiff.ts` first so your new pages match the exact `hx-*` layout, accessibility, theme variables, and command palette integration!

OWNED FILES ONLY:
- `src/shared/devTools.ts` (new)
- `src/renderer/http/regexPage.ts` (new)
- `src/renderer/http/diffPage.ts` (new)
- `src/renderer/http/converterPage.ts` (new)
- `src/renderer/http/toolPages.css`
- `src/renderer/components/toolsView.ts`
- `src/renderer/commands/builtin.ts`
- `tests/unit/devTools.test.ts` (new)

REQUIREMENTS:
1. **Pure Tool Engines (`src/shared/devTools.ts`):**
   - **Regex Tester:** `evaluateRegex(pattern, flags, input, replacement?)` — safe regex compilation with clear error reporting, bounded match iteration (e.g. max 500 matches, zero-length advance guard so `/a*/g` never infinite-loops!), match spans (`start`, `end`, `match`, `groups`, `namedGroups`), and optional replace preview.
   - **Text Diff:** `computeTextDiff(left, right, { ignoreWhitespace, ignoreCase })` — builds line-by-line diff hunks + added/removed/unchanged line counts (reusing `src/shared/lineDiff.ts` if suitable).
   - **Dev Converter:**
     - `parseTimestamp(input)` — converts Unix seconds, Unix milliseconds, or ISO/date string to ISO-8601 UTC, local string, relative time, and Unix s/ms.
     - `describeCron(expr, fromDate?, count = 5)` — validates standard 5-field cron (`min hour dom month dow` with `*`, `*/n`, ranges, lists), returns human-readable description and next `count` UTC/local run timestamps (bounded search so invalid/impossible dates like Feb 31 fail fast cleanly).
     - `convertEncoding(mode, direction, input)` — Base64, Base64URL, URL percent-encoding, and Hex encode/decode with UTF-8 correctness and clear validation errors.
2. **Three New UI Pages (`regexPage.ts`, `diffPage.ts`, `converterPage.ts` + `toolPages.css`):**
   - Match `jwtPage.ts` / `jsonPage.ts` polish: clean header, responsive two-column / stacked layout, keyboard-accessible controls, `dir="auto"`, copy buttons, sample/clear buttons, and inline validation status without jarring layout shifts.
   - **Regex Tester:** pattern + flags toggles (`g`, `i`, `m`, `s`, `u`), quick presets (Email, UUID, URL, IPv4, Semver, ISO Date), highlighted matches preview, match/capture-group list, and replacement preview.
   - **Text Diff:** two editable panes (Left / Right) with Swap, Clear, Ignore whitespace, Ignore case toggles, summary counts (`+N / -M`), and unified diff view with line numbers.
   - **Dev Converter:** unified clean workspace with three sections/cards (Timestamps, Cron expression + next runs, Base64/Base64URL/URL/Hex encoder-decoder).
3. **Navigation & Command Palette:**
   - Register `'regex'`, `'diff'`, `'converter'` in `src/renderer/components/toolsView.ts` (`ToolsView`).
   - Add command palette actions in `src/renderer/commands/builtin.ts` (find where `jwt` / `json` / `encrypt` tools are registered in `builtin.ts` and add `Regex tester`, `Text diff`, `Dev converter` right beside them!).
4. **Tests:**
   - Write thorough unit tests in `tests/unit/devTools.test.ts` covering regex zero-length match safety, named groups, replace, text diff options, timestamp edge cases, cron next-run calculation (including impossible Feb 30/31 guard), and UTF-8 Base64/Base64URL/URL/Hex round-trips.
   - Run `npx vitest run tests/unit/devTools.test.ts tests/unit/jsonTools.test.ts tests/unit/jwt.test.ts`.

Return a concise summary of changes and test results.
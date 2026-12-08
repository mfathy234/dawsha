# Agent status implementation plan

**Goal:** Reliable agent state, safe programmatic prompts, and recoverable pane layouts.

**Architecture:** Keep the vanilla TypeScript renderer and existing IPC. Shared declarative rules resolve state and explanations; main loads validated local overrides. All six preferences live in `Settings.agentStatus`, in one Agent status section, and travel with settings exports.

**Constraints:** Preserve legacy detection when enhanced detection is off. Default all six preferences on. Credit herdr where its patterns are adapted. No screenshots or redesign. New functions stay below 50 lines and modules below 800 lines; extract helpers from existing large modules.

## Detection and settings

- [ ] Add failing fixtures for legacy, title spinners, Claude forms/MCP/workflows, Codex trust/update/live prompts, Gemini approvals, stale output, rule explanations and override validation.
- [ ] Add per-agent rule data, types, engine, main override loader and existing IPC settings-load payload integration.
- [ ] Add failing preference tests, then defaults/migration, searchable Agent status controls, export/import validation and labels.
- [ ] Connect xterm title changes to activity and derived status; spinner removal releases to normal timing, blocked state remains urgent.
- [ ] Run detection, settings, session-state and related existing tests; review and commit.

## Programmatic sends

- [ ] Audit every prompt write path; add failing tests for blocked refusal, toggles, late approval races, allowed approval answers and five-second no-start notice.
- [ ] Centralize guard enforcement across local and main/remote sends and route all listed features through it.
- [ ] Verify targeted tests, review and commit.

## Restore

- [ ] Add failing tests for missing restored folders and disabled behavior, timed snapshots, retention and corrupt-file backup.
- [ ] Preserve missing-folder panes with Choose folder/Close recovery. Add bounded snapshots and the Restore an earlier layout palette list.
- [ ] Verify targeted tests, review and commit.

## Review focus and delivery

- Stale approval text above a newer prompt must not block sends.
- Live footer detection must preserve column position and ignore quoted prompt text.
- An approval appearing between paste and delayed Enter must stop submission.
- Invalid local overrides must leave built-in rules intact and explain the error.
- Missing folders and corrupt persisted snapshots must preserve recoverable user data.
- [ ] Update CHANGELOG and relevant documentation; run typecheck and full unit suite, inspect diff and independent review, fix findings, commit with requested coauthor trailer. Do not push.

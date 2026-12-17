You are implementing Track 1 (Missions v2: Verification Gates & Safe Branch Merge-Back) for Dawsha 1.16.4.

CRITICAL WORKSPACE RULES:
- Work ONLY inside `C:\Users\tuy_2\Desktop\Work\dawsha-1164`. Every file path you read/edit/write MUST start with `C:\Users\tuy_2\Desktop\Work\dawsha-1164\`. Any `run_command` MUST start with `cd C:\Users\tuy_2\Desktop\Work\dawsha-1164;`.
- Do NOT edit `src/preload/index.ts`, `src/shared/ipc.ts`, `src/main/ipc.ts`, `package.json`, or `CHANGELOG.md`. Report the exact `missions` preload methods you added to `MissionsApi` in your final message so the integrator wires `src/preload/index.ts`.
- Read existing code before editing so you follow Dawsha's exact conventions, security guards (path validation, bounded stdout/stderr, timeout, no shell injection), and UI styling.

OWNED FILES ONLY:
- `src/shared/missions.ts`
- `src/main/missions/store.ts`
- `src/main/missions/engine.ts`
- `src/main/missions/ipc.ts`
- `src/main/missions/verify.ts` (new)
- `src/main/missions/merge.ts` (new)
- `src/renderer/missionBoard.ts`
- `src/renderer/missionWizard.ts`
- `src/renderer/components/missionsView.ts`
- `src/renderer/components/missions.css`
- `tests/unit/missionVerifyMerge.test.ts` (new)

REQUIREMENTS:
1. **Task Verification Gates:**
   - Add optional `verifyCommand?: string` on `MissionTask` in `src/shared/missions.ts` (validated safely: bounded length <= 300 chars, single-line, no NUL).
   - Add `verifyStatus?: 'pending' | 'passed' | 'failed' | 'error'` and `verifyOutput?: string` and `mergedAt?: number` on `MissionView['tasks'][number]` (and persist safely in `src/main/missions/store.ts` with backward-compatible SQLite column migration).
   - Implement `src/main/missions/verify.ts`: when a task has `verifyCommand`, run it in a temporary detached worktree checked out at the worker's `checkpoint` SHA (clean up worktree in `finally`), bounded timeout (60s) and output cap (e.g. 16 KB), returning `{ status: 'passed' | 'failed' | 'error', output: string }`.
   - Integrate into `MissionEngine` (`src/main/missions/engine.ts`): after `work` succeeds with a checkpoint and `task.verifyCommand` is set, run the verification gate automatically before transitioning/dispatching `review` (or include verification result & truncated output in the reviewer's `feedback`/context and record a mission event). If the verification gate fails, still keep it visible in the task details (or fail/requeue cleanly according to `MissionEngine` state machine—make sure existing mission tests keep passing!).
2. **Mission Branch Diff & Safe Merge-Back:**
   - Implement `src/main/missions/merge.ts` + IPC handlers `'missions:diff'` and `'missions:merge'` in `src/main/missions/ipc.ts`, plus `diff(id, taskId)` and `merge(id, taskId)` on `MissionsApi` in `src/shared/missions.ts`:
     - `diff`: returns changed files (`git diff --stat` / per-file diff truncated safely) between the task's base commit (`plan.bases[task.repo]`) and the task's `checkpoint` / `branch`.
     - `merge`: verifies the project checkout is clean (no uncommitted conflicts on touched paths), checks out / cherry-picks or merges `branch` cleanly into the project's current branch using `--no-commit` / `git merge` or `cherry-pick` safely (aborting cleanly if conflicts occur and returning a clear error), records `mergedAt` in `MissionStore` and an event.
3. **UI in Missions Workspace:**
   - In `src/renderer/missionWizard.ts` / `missionsView.ts`: allow editing an optional **Verification command** per task (with a clear note that verification commands execute locally after implementation).
   - In `src/renderer/missionBoard.ts` / `src/renderer/components/missionsView.ts` / `missions.css`: in the task details pane, show verification gate status badge + collapsible output log, and for completed tasks with a branch/checkpoint, show **Inspect diff** (inline diff viewer in the details pane) and **Merge into checkout** button (with confirmation dialog and clear merged badge).
4. **Tests:**
   - Write comprehensive unit tests in `tests/unit/missionVerifyMerge.test.ts` covering `verifyCommand` validation, SQLite migration/persistence, git worktree diff + clean merge + conflict abort, and UI model helpers.
   - Run `npx vitest run tests/unit/missionVerifyMerge.test.ts tests/unit/missions.test.ts tests/unit/missionEngine.test.ts tests/unit/missionBoard.test.ts tests/unit/missionIpc.test.ts` and ensure all pass.

Return a concise summary of changes, test results, and exact `preload/index.ts` lines needed for `missions.diff` and `missions.merge`.
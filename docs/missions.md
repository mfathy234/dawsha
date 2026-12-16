# Missions

Open **Missions** in the top bar. The first visit opens a new plan. Saving a draft never starts a worker.

## Try one small change

1. Paste the following plan or import one or more Markdown, text or selectable-text PDF files. You can also import a GitHub issue or Azure work item by selecting its project and number, or bring unfinished tasks from a saved mission into a new plan. Review the imported text before continuing.

   ```markdown
   # Documentation
   - Update README.md with the local test command
   ```
2. Choose a project registered at a Git repository root. Dawsha reads committed filenames at the current revision. Unsaved files and local edits stay in your checkout.
3. Review file suggestions and answer questions in the constraints. Headings and unfinished list items are used to find milestones and tasks. Acceptance criteria under a task, or in an acceptance-criteria section, become editable reviewer checks. A **Files** section can suggest ownership paths, and **Out of scope** text is added to the constraints. Markdown tables work too: each row becomes a task named by its first cell, with the other cells listed under their column headings. A **What counts as success** or **Success metrics** section goes to the constraints. Documents can be up to 64,000 characters and 128,000 UTF-8 bytes; the constraints and each task's description and checks can hold 16,000 characters. Check ambiguous paths manually; the planner cannot infer every dependency from prose.
4. Edit each task. Use exact relative filenames, one per line. For example, set the criterion to “The README includes the command npm test in a code block.” A reviewer reads the changed files against each criterion. Workers cannot execute shell commands or run a test suite.
5. Choose at least two workers from the list. One must do the work (Claude implementer or Codex implementer). A different worker must review the checkpoint. Keep two workers on the primary provider for manual routing. Select automatic switching only if the task data may go to the other selected providers.
6. Review and save. Select **Approve and start** when the scope, provider access and quota estimates look right. The default pauses after each assignment. Resume to dispatch the next one, including reviews.

## Scope and privacy

Dawsha uses your installed, signed-in Claude Code or Codex CLI. Check the account before approving. A worker receives its role instructions, task details, criteria, constraints and the committed contents of the specified files. A reviewer receives the earlier and proposed versions. Exclude credentials and sensitive files yourself. Automatic checks catch only some secrets. The mission database and local Git branches persist on this computer. Treat them as project data.

Use small tasks with regular UTF-8 text files. The current runner reads up to 100,000 characters per input set, accepts whole-file additions and edits, and rejects deletions, links and edits outside the file list. It uses temporary Git worktrees with an isolated index. Each successful edit creates a local branch under `mission/`. The task panel shows the branch and checkpoint. Review the diff and run your own build and tests before merging. Dawsha does not automatically integrate, push or publish those branches.

## Routing and recovery

The scheduler runs while Dawsha is open. It checks dependencies, current worker permissions, overlapping paths, estimated usage and the reserve. Stale or absent quota readings block new assignments. Quota percentages are estimates. The scheduler cannot guarantee actual provider consumption. Refresh the signed-in CLI's usage data if the mission stays waiting.

- **Pause** prevents new assignments. Active work can finish. **Stop worker** requests cancellation.
- **Hand off task** assigns an idle task to an eligible member. A replacement starts from the last saved checkpoint. Output lost before a checkpoint is unavailable.
- **Retry** requeues a failed task. Resume the paused mission after resolving failures.
- After an interruption, confirm the old process has stopped before choosing **Recover task**.
- **Edit plan** becomes available when no workers are active and the mission is not running. Changes to scope, constraints, base commits or task definitions can reset dependent tasks. Check the impact before saving and approving again.

The activity tab shows the latest 100 recorded events. Shared state shows the constraints, base revisions and task checkpoints. Cross-repository prerequisites control ordering. Each repository keeps its own Git history.

## Agent access from chats

**Agent access to Missions**, at the top of the Missions workspace, is off by default. When on, regular Claude and Codex panes get the `dawsha-missions` MCP server for missions in their own project. Open a new pane after turning it on. Turning it off revokes access immediately, including for open panes. It is separate from the HTTP agent access setting and is not included in settings export.

| Tool | Input | Result |
| --- | --- | --- |
| `missions_list` | none | Lists missions |
| `missions_status` | `id` | Shows one mission's status |
| `missions_draft` | `document` | Saves an unapproved draft |

`document` is inline plain text or Markdown, up to 64,000 characters and 128,000 UTF-8 bytes, enough for a full multi-phase plan. It is not a file path.

Agents cannot approve, start or run missions, or edit existing plans. The tools do not return secrets, raw logs or unrestricted paths. Review each draft in Missions before approving it.

## SQL Server catalog browsing

In **Services → Databases**, use the database selector in the explorer to switch among online catalogs available to your SQL Server login. The choice changes the current browsing and query context only; it does not rewrite the saved connection. Tabs opened from different catalogs keep their own context and include the catalog in the tab name.

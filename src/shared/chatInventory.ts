/**
 * What one agent session used: its to-do list, the connectors it called (with every call), the files it read,
 * edited or created, and the skills it ran. Built in the main process from the session log and shown in the
 * Side panel's "In this chat" tab.
 */
import type { TodoStatus } from './chatCards'

export interface PlanStep {
  text: string
  status: TodoStatus
  /** The present-tense form Claude gives a step ("Running tests"), shown while it is in progress. */
  active?: string
  /** The id TaskCreate gave the step, so a later TaskUpdate finds it. */
  id?: string
}

export interface InventoryPlan {
  title: string
  steps: PlanStep[]
  /** Time of the last change in ms since the epoch; 0 before any. */
  updatedAt: number
}

export interface ConnectorCall {
  /** The tool call id from the log. */
  id: string
  /** The tool in words: "search threads". */
  tool: string
  /** The call's main argument, short: a query, an id, a file name. */
  summary: string
  /** Ms since the epoch; 0 when the log has no time. */
  at: number
  failed: boolean
  /** Made by a sub-agent (helper) rather than the session itself. */
  byHelper: boolean
}

export interface ConnectorEntry {
  /** Stable grouping key: the same for every spelling of one server. */
  key: string
  name: string
  /** The server id as logged the last time. */
  server: string
  /** Every call, including those dropped from `calls` by the cap. */
  count: number
  failed: number
  lastAt: number
  /** Oldest first, the newest INVENTORY_MAX_CALLS. */
  calls: ConnectorCall[]
}

export interface FileTouch {
  /** As the agent named it, usually absolute. */
  path: string
  reads: number
  edits: number
  /** The session wrote the file whole (Write, or an apply_patch Add File). */
  created: boolean
  added: number
  removed: number
  lastAt: number
  /** Every touch came from a sub-agent. */
  byHelper: boolean
  /** Every touch was read from a shell command (cat, sed -i, Get-Content, a > redirect) rather than a file tool. */
  viaShell: boolean
  /**
   * Git shows the file changed while the session ran, and nothing in the log says how: a script, a generator
   * (dotnet ef, npm init) or inline code wrote it. Its edit and create marks come from git.
   */
  seenByGit: boolean
}

/** A file git shows changed while the session ran: in a commit the session made, or uncommitted and written since it started. */
export interface GitChange {
  /** Absolute, with forward slashes. */
  path: string
  kind: 'create' | 'edit'
}

/** When and where the session worked, so its changes can be checked against git. */
export interface SessionActivity {
  /** The first time the readable part of the log names; 0 when it names none. */
  startedAt: number
  /**
   * Each commit the session made and the folder it ran in, oldest first, the newest INVENTORY_MAX_COMMITS. `sha` is
   * the commit Claude Code recorded for the call; it is empty when the log does not say (Codex, older versions).
   */
  commits: SessionCommit[]
  /**
   * When the session's shell commands ran, merged, oldest first, the newest INVENTORY_MAX_RUNS. A change git sees
   * counts only when it was written inside one. `to` is 0 while a command still runs.
   */
  runs: CommandWindow[]
  /** The folders the session's commands ran in, most recent last, the newest INVENTORY_MAX_FOLDERS. */
  folders: string[]
}

export interface SessionCommit {
  at: number
  cwd: string
  sha: string
}

export interface CommandWindow {
  from: number
  to: number
}

/** One shell command the session ran. */
export interface CommandRun {
  /** The tool call id from the log. */
  id: string
  /** The command, on one line and bounded. */
  text: string
  /** What the agent said the command is for, when it said ("Run the tests"); '' otherwise. */
  description: string
  at: number
  /** The command exited with an error. */
  failed: boolean
  byHelper: boolean
}

export interface CommandSummary {
  /** Every command, including those dropped from `recent` by the cap. */
  count: number
  failed: number
  /** Newest first, the newest INVENTORY_MAX_COMMANDS. */
  recent: CommandRun[]
}

export type SkillVia = 'tool' | 'command' | 'read'

export interface SkillUse {
  name: string
  uses: number
  lastAt: number
  /** How it was used the last time: the Skill tool, a typed slash command, or a read of its SKILL.md. */
  via: SkillVia
  /** Its SKILL.md, from the folder the log names when the skill runs; missing until a run names it. */
  path?: string
}

/** A page the session published to claude.ai with the Artifact tool. */
export interface ArtifactEntry {
  /** The page's link, or `file:<path>` until a result names one. */
  key: string
  /** The claude.ai link; empty until a result names one. */
  url: string
  title: string
  /** The local file last published from; empty for a page made from a type. */
  file: string
  /** Successful publishes and updates of this page. */
  publishes: number
  lastAt: number
  /** The last publish of it failed. */
  failed: boolean
  deleted: boolean
}

export type PullHost = 'github' | 'azure'
/** What the session did to a pull request: opened, merged or closed it, or only looked at it. */
export type PullState = 'opened' | 'merged' | 'closed' | 'seen'

/** A GitHub or Azure DevOps pull request the session worked with. */
export interface PullEntry {
  /** The link, lower-cased. */
  key: string
  url: string
  host: PullHost
  /** owner/repo on GitHub, project/repo on Azure DevOps. */
  repo: string
  number: number
  /** The title it was opened with; empty when the session did not open it. */
  title: string
  state: PullState
  lastAt: number
}

export type HelperStatus = 'running' | 'done' | 'failed' | 'stopped'

/** How a helper ended, from the notification in the session's own log. */
export interface HelperNote {
  /** The helper's agent id. */
  id: string
  status: HelperStatus
  /** The usage the notification reports; 0 when it gives none. */
  tokens: number
  durationMs: number
}

/** A sub-agent the session started, read from its own transcript (Claude) or rollout (Codex). */
export interface HelperEntry {
  id: string
  /** The kind of helper: worker, Explore, ... */
  type: string
  description: string
  model: string
  status: HelperStatus
  /** Ms since the epoch; 0 before it wrote anything. */
  startedAt: number
  /** 0 while running. */
  endedAt: number
  /** 0 while running; the screen counts up from startedAt then. */
  durationMs: number
  /** Output tokens so far while running; the total the session reported when it ended. */
  tokens: number
  tokensFinal: boolean
  /** The latest tool call as a phrase; empty before the first. */
  activity: string
  /** The last few activities, oldest first. */
  recent: string[]
  branch: string
  worktree: string
}

/** An MCP server Claude Code could not connect to when the session started or last retried. */
export interface FailedServer {
  /** The same grouping key as a connector of that server. */
  key: string
  name: string
  /** The server id as logged. */
  server: string
  /** The log's own words, such as "Version negotiation probe timed out after 5000ms"; may be empty. */
  error: string
  at: number
}

export interface ChatInventory {
  plan: InventoryPlan
  /** Most recently used first. */
  connectors: ConnectorEntry[]
  files: FileTouch[]
  /** Most recently used first. */
  skills: SkillUse[]
  /** Servers whose connection failed and has not been used successfully since. Claude sessions only. */
  failedServers: FailedServer[]
  /** Most recently published first. Claude sessions only. */
  artifacts: ArtifactEntry[]
  pulls: PullEntry[]
  /** Calls awaiting a verified repository remote; resolved by the main process without guessing links. */
  unresolvedPulls?: import('./inventoryPulls').PullResolution[]
  /** What the session's log says about how its helpers ended. Read by the main process, which builds `helpers` from it. */
  helperNotes: HelperNote[]
  /** Running first, then the newest. Filled by the main process from the helpers' own transcripts. */
  helpers: HelperEntry[]
  /** Every shell command the session ran, newest first. */
  commands: CommandSummary
  activity: SessionActivity
}

export const INVENTORY_MAX_CALLS = 200
export const INVENTORY_MAX_COMMITS = 50
export const INVENTORY_MAX_FOLDERS = 20
export const INVENTORY_MAX_RUNS = 300
export const INVENTORY_MAX_FILES = 2000
export const INVENTORY_MAX_COMMANDS = 100
export const INVENTORY_SUMMARY_MAX = 80
export const INVENTORY_COMMAND_MAX = 300

export const EMPTY_PLAN: InventoryPlan = { title: '', steps: [], updatedAt: 0 }
export const EMPTY_COMMANDS: CommandSummary = { count: 0, failed: 0, recent: [] }
export const EMPTY_ACTIVITY: SessionActivity = { startedAt: 0, commits: [], runs: [], folders: [] }
export const EMPTY_INVENTORY: ChatInventory = { plan: EMPTY_PLAN, connectors: [], files: [], skills: [], failedServers: [], artifacts: [], pulls: [], helperNotes: [], helpers: [], commands: EMPTY_COMMANDS, activity: EMPTY_ACTIVITY }

export type InventoryAgent = 'claude' | 'codex' | 'agy'

export const inventoryAgent = (agent: unknown): agent is InventoryAgent => agent === 'claude' || agent === 'codex' || agent === 'agy'

export interface InventoryRequest {
  agent: InventoryAgent | 'shell'
  sessionId: string
  folder: string
  /** The version the caller already holds; an unchanged log answers 'unchanged'. */
  version?: string
}

export type InventoryResult =
  | { status: 'ok'; inventory: ChatInventory; version: string; truncated: boolean; modifiedAt: number }
  | { status: 'unchanged' }
  | { status: 'no-session' }
  | { status: 'unsupported' }

export interface InventoryApi {
  read(request: InventoryRequest): Promise<InventoryResult>
}

export const INVENTORY_IPC = {
  read: 'inventory:read'
} as const

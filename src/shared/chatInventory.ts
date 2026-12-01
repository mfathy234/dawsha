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

export interface ChatInventory {
  plan: InventoryPlan
  /** Most recently used first. */
  connectors: ConnectorEntry[]
  files: FileTouch[]
  /** Most recently used first. */
  skills: SkillUse[]
  commands: CommandSummary
}

export const INVENTORY_MAX_CALLS = 200
export const INVENTORY_MAX_FILES = 2000
export const INVENTORY_MAX_COMMANDS = 100
export const INVENTORY_SUMMARY_MAX = 80
export const INVENTORY_COMMAND_MAX = 300

export const EMPTY_PLAN: InventoryPlan = { title: '', steps: [], updatedAt: 0 }
export const EMPTY_COMMANDS: CommandSummary = { count: 0, failed: 0, recent: [] }
export const EMPTY_INVENTORY: ChatInventory = { plan: EMPTY_PLAN, connectors: [], files: [], skills: [], commands: EMPTY_COMMANDS }

export type InventoryAgent = 'claude' | 'codex'

export const inventoryAgent = (agent: unknown): agent is InventoryAgent => agent === 'claude' || agent === 'codex'

export interface InventoryRequest {
  agent: 'claude' | 'codex' | 'gemini' | 'shell'
  sessionId: string
  folder: string
  /** The version the caller already holds; an unchanged log answers 'unchanged'. */
  version?: string
}

export type InventoryResult =
  | { status: 'ok'; inventory: ChatInventory; version: string; truncated: boolean }
  | { status: 'unchanged' }
  | { status: 'no-session' }
  | { status: 'unsupported' }

export interface InventoryApi {
  read(request: InventoryRequest): Promise<InventoryResult>
}

export const INVENTORY_IPC = {
  read: 'inventory:read'
} as const

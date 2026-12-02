/**
 * The first message of a "Continue in a new session" run, built from what the In this chat tab knows: the to-do
 * list with its statuses, the files the session created or edited, its latest commands, the connectors and skills it used and the
 * pages it published. Pure, so the person can read and edit the text before it is sent.
 */
import type { TodoStatus } from './chatCards'
import type { ChatInventory, FileTouch } from './chatInventory'
import { relativeTo } from './inventoryTree'

export interface HandoffContext {
  folder: string
  /** Shown as the old session's name, such as "Claude Code". */
  agentName: string
}

/** Newest commands listed in the handoff. */
export const HANDOFF_COMMANDS_MAX = 5

/** Names listed per group before "and N more". */
export const HANDOFF_LIST_MAX = 30

const MARKS: Record<TodoStatus, string> = { completed: '[x]', in_progress: '[~]', pending: '[ ]' }
const MARK_LEGEND = '[x] done, [~] in progress, [ ] not started'

function listed(lines: readonly string[]): string[] {
  const shown = lines.slice(0, HANDOFF_LIST_MAX)
  return lines.length > shown.length ? [...shown, `- and ${lines.length - shown.length} more`] : shown
}

const section = (title: string, lines: readonly string[]): string[] => (lines.length === 0 ? [] : ['', `${title}:`, ...lines])

const where = (folder: string, touch: FileTouch): string => relativeTo(folder, touch.path) ?? touch.path

function todoLines(inventory: ChatInventory): string[] {
  const { plan } = inventory
  if (plan.steps.length === 0) return []
  const title = plan.title ? [`Plan: ${plan.title}`] : []
  return [...title, ...plan.steps.map((step, index) => `${index + 1}. ${MARKS[step.status]} ${step.text}`)]
}

function fileLines(inventory: ChatInventory, folder: string): { created: string[]; edited: string[] } {
  const changed = inventory.files.filter((file) => file.edits > 0 || file.created)
  return {
    created: changed.filter((file) => file.created).map((file) => `- ${where(folder, file)}`),
    edited: changed.filter((file) => !file.created).map((file) => `- ${where(folder, file)}`)
  }
}

function commandLines(inventory: ChatInventory): string[] {
  const { count, failed, recent } = inventory.commands
  const lines = [...recent].slice(0, HANDOFF_COMMANDS_MAX).reverse().map((run) => `- ${run.description || run.text}${run.failed ? ' (failed)' : ''}`)
  return count > lines.length ? [...lines, `- ${count} in all${failed > 0 ? `, ${failed} failed` : ''}`] : lines
}

const callsOf = (count: number): string => `${count} call${count === 1 ? '' : 's'}`

/** The handoff prompt for a session that ran in `context.folder`. */
export function buildHandoff(inventory: ChatInventory, context: HandoffContext): string {
  const files = fileLines(inventory, context.folder)
  const connectors = inventory.connectors.map((entry) => `- ${entry.name} (${callsOf(entry.count)}${entry.failed > 0 ? `, ${entry.failed} failed` : ''})`)
  const skills = inventory.skills.map((skill) => `- ${skill.name}`)
  const artifacts = inventory.artifacts.filter((artifact) => !artifact.deleted).map((artifact) => `- ${artifact.title || artifact.file || 'Artifact'}${artifact.url ? ` ${artifact.url}` : ''}`)
  const pulls = inventory.pulls.map((pull) => `- ${pull.title || `${pull.repo} #${pull.number}`} (${pull.state}) ${pull.url}`)
  const todo = todoLines(inventory)
  const unfinished = inventory.plan.steps.some((step) => step.status !== 'completed')
  return [
    `I am continuing work from an earlier ${context.agentName} session in this folder: ${context.folder}`,
    'That session is not available to you, so this is what it did.',
    ...section(`To-do list (${MARK_LEGEND})`, todo),
    ...section('Files it created', listed(files.created)),
    ...section('Files it edited', listed(files.edited)),
    ...section('Connectors it used', listed(connectors)),
    ...section('Latest commands it ran', commandLines(inventory)),
    ...section('Skills it used', listed(skills)),
    ...section('Pages it published', listed(artifacts)),
    ...section('Pull requests it worked on', listed(pulls)),
    '',
    unfinished ? 'Look at the current state of these files first, then carry on with the first step that is not done.' : 'Look at the current state of these files first, then ask me what to do next.'
  ].join('\n')
}

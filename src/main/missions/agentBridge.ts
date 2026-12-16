import { realpath } from 'node:fs/promises'
import { RateLimiter } from '../../shared/agentControlRate'
import type { CliReply, CliRequest } from '../../shared/cli'
import { MISSION_DOCUMENT_BYTES, MISSION_DOCUMENT_CHARS, MISSION_LABEL_CHARS } from '../../shared/missionLimits'
import { analyze, screenText, sourceText } from '../../shared/missionPlanning'
import { validatePlan, type MissionView, type Plan } from '../../shared/missions'
import { resolveWorkers } from '../../shared/missionWorkers'
import type { AgentKind, Project, Settings } from '../../shared/types'
import { repoRoot } from '../gitCommit'
import type { PaneRegistry } from '../paneRegistry'
import { readInventory } from './inventory'

export interface MissionAgentBridgeDeps {
  panes: PaneRegistry
  settings(): Pick<Settings, 'projects' | 'missionAgentAccess'>
  /** The same store and engine the Missions window uses. */
  missions(): { store: { create(plan: Plan): string }; engine: { list(): MissionView[] } }
}

interface Caller {
  paneId: string
  agent: AgentKind
  cwd: string
}

const MAX_LISTED = 50
const MAX_QUESTIONS = 20
const LABEL_CHARS = 200
// Tab, line feed and carriage return are the only control characters a document needs.
const UNPLAIN = /[\x00-\x08\x0b\x0c\x0e-\x1f\x7f\u202a-\u202e\u2066-\u2069]/
// Credential forms that sourceText does not cover.
const MORE_SECRETS = /eyJ[\w-]{8,}\.[\w-]{8,}\.[\w-]+|AIza[\w-]{30,}|xox[abprs]-[\w-]{10,}|(?:pwd|passwd|accountkey|sharedaccesskey|client_secret)\s*=\s*\S/i
const ABSOLUTE_PATH = /(?:\b[A-Za-z]:[\\/]|\\\\|(?<![\w./-])~?\/(?=[\w.]))[^\s\x60'")\]]*/g

function fail(code: string, message: string): never {
  throw Object.assign(new Error(message), { code, safe: true })
}

/** Planning errors are fixed sentences; anything from the system (with an error code) may name private paths. */
async function planning<T>(step: () => T | Promise<T>): Promise<T> {
  try {
    return await step()
  } catch (error) {
    const cause = error as Error & { code?: unknown }
    if (cause.code !== undefined) throw error
    return fail('bad_request', cause.message)
  }
}

function hasSecret(text: string): boolean {
  if (MORE_SECRETS.test(text)) return true
  try {
    screenText(text.slice(0, MISSION_LABEL_CHARS) || '-')
    return false
  } catch {
    return true
  }
}

/** One short line of plan text, without credentials or places on this computer. */
function label(text: string): string {
  const line = text.split('\n')[0].trim()
  if (hasSecret(line)) return '[hidden]'
  return line.replace(ABSOLUTE_PATH, '[path]').slice(0, LABEL_CHARS)
}

function summary(mission: MissionView) {
  return {
    id: mission.id,
    title: label(mission.plan.title),
    status: mission.status,
    revision: mission.revision,
    tasks: {
      total: mission.tasks.length,
      done: mission.tasks.filter(t => t.state === 'done').length,
      failed: mission.tasks.filter(t => t.state === 'failed').length
    }
  }
}

function blockedReason(mission: MissionView, index: number): string | undefined {
  const progress = mission.tasks[index]
  if (progress.state === 'done') return undefined
  if (progress.orphaned) return 'Interrupted. Recover it in Dawsha.'
  if (progress.state === 'failed') return `Failed after ${progress.attempts} attempts. Retry or hand it off in Dawsha.`
  if (progress.active) return undefined
  const done = new Set(mission.plan.tasks.filter((_, i) => mission.tasks[i].state === 'done').map(t => t.id))
  const unmet = mission.plan.tasks[index].needs.filter(id => !done.has(id))
  if (unmet.length) return `Waiting for ${unmet.join(', ')}.`
  if (mission.status === 'draft') return 'Waiting for approval in Dawsha.'
  return mission.status === 'paused' ? 'The mission is paused.' : undefined
}

function detail(mission: MissionView) {
  return {
    ...summary(mission),
    waiting: mission.waiting,
    tasks: mission.plan.tasks.map((task, i) => ({
      id: task.id,
      title: label(task.title),
      state: mission.tasks[i].state,
      attempts: mission.tasks[i].attempts,
      active: mission.tasks[i].active,
      needs: task.needs,
      blocked: blockedReason(mission, i)
    }))
  }
}

const within = (mission: MissionView, root: string): boolean =>
  mission.plan.tasks.every(t => t.repo === root) && Object.keys(mission.plan.bases ?? {}).every(repo => repo === root)

/** What the dawsha-missions MCP server may do: list, read and draft, for the calling pane's repository only. */
export class MissionAgentBridge {
  private readonly limiter = new RateLimiter({
    start: { max: 5, windowMs: 60_000 },
    prompt: { max: 30, windowMs: 60_000 },
    other: { max: 60, windowMs: 60_000 }
  })

  constructor(private readonly deps: MissionAgentBridgeDeps) {}

  forgetPane(paneId: string): void {
    this.limiter.forget(paneId)
  }

  async handle(request: CliRequest): Promise<CliReply> {
    try {
      const caller = this.authorize(request)
      const [, action, ...rest] = request.args
      if (!this.limiter.take(caller.paneId, action === 'draft' ? 'start' : 'other', Date.now()).ok) {
        fail('rate_limited', 'Too many mission commands from this pane. Try again in one minute.')
      }
      const result = await this.run(request, caller, action, rest)
      return { ok: true, exit: 0, out: JSON.stringify({ ok: true, result }) }
    } catch (error) {
      const cause = error as Error & { code?: string; safe?: boolean }
      const shown = cause.safe
        ? { code: cause.code, message: cause.message }
        : { code: 'other', message: 'The mission command failed. Open Missions in Dawsha.' }
      return { ok: false, exit: 1, out: JSON.stringify({ ok: false, error: shown }) }
    }
  }

  /** Runs on arrival and again after every wait, so turning access off or closing the pane takes effect at once. */
  private authorize(request: CliRequest): Caller {
    const identity = this.deps.panes.authenticate(request.pane?.id, request.pane?.token)
    if (!identity || identity.agent === 'shell') fail('unauthorized', 'Run this from an agent pane Dawsha started.')
    if (this.deps.settings().missionAgentAccess !== true) fail('missions_access_off', 'Mission access for agents is off in Dawsha Settings.')
    return { paneId: identity.paneId, agent: identity.agent, cwd: identity.cwd }
  }

  private async run(request: CliRequest, caller: Caller, action: string, rest: string[]): Promise<unknown> {
    const arity = action === 'list' ? 0 : action === 'status' || action === 'draft' ? 1 : -1
    if (rest.length !== arity) fail('bad_request', 'Use missions list, missions status <id> or missions draft <document>.')
    if (action === 'draft') return this.draft(request, caller, rest[0])
    const { root } = await this.project(caller.cwd)
    this.authorize(request)
    const visible = this.deps.missions().engine.list().filter(m => within(m, root))
    if (action === 'list') return visible.slice(0, MAX_LISTED).map(summary)
    const mission = visible.find(m => m.id === rest[0])
    if (!mission) fail('not_found', 'No such mission in this project.')
    return detail(mission)
  }

  /** The registered project whose repository root holds the pane's folder. */
  private async project(cwd: string): Promise<{ project: Project; root: string }> {
    const real = (folder: string): Promise<string | null> => realpath(folder).catch(() => null)
    const top = await repoRoot(await real(cwd))
    const root = top ? await real(top) : null
    if (root) {
      for (const project of this.deps.settings().projects) {
        if (await real(project.folder) === root) return { project, root }
      }
    }
    return fail('no_project', 'This pane is not in a repository registered as a Dawsha project.')
  }

  private async draft(request: CliRequest, caller: Caller, document: string) {
    if (document.length > MISSION_DOCUMENT_CHARS || Buffer.byteLength(document, 'utf8') > MISSION_DOCUMENT_BYTES) {
      fail('bad_request', `The document is limited to ${MISSION_DOCUMENT_CHARS.toLocaleString('en-US')} characters and ${MISSION_DOCUMENT_BYTES.toLocaleString('en-US')} bytes.`)
    }
    if (UNPLAIN.test(document) || MORE_SECRETS.test(document)) {
      fail('bad_request', 'Use plain text or Markdown without control characters or credentials.')
    }
    const text = await planning(() => sourceText(document))
    const { project } = await this.project(caller.cwd)
    const inventory = await planning(() => readInventory(this.deps.settings().projects, project.id))
    const { tasks, questions, constraints, title } = await planning(() => analyze(text, [inventory]))
    if (tasks.some(t => !t.repo || !t.paths.length)) {
      fail('bad_request', 'Name the files each task changes, for example with a "Files:" line under the task.')
    }
    const plan: Plan = {
      title,
      constraints: constraints || 'Change only the listed files. Preserve existing behavior outside the goal.',
      tasks,
      workers: resolveWorkers(
        [`${caller.agent}-implementer`, `${caller.agent}-reviewer`].map(id => ({ id, provider: caller.agent })), false),
      bases: { [inventory.root]: inventory.head },
      parallel: 1, reserve: 20, retries: 1, autonomy: 'step', allowSwitch: false
    }
    await planning(() => validatePlan(plan))
    this.authorize(request)
    if (!this.deps.settings().projects.some(p => p.id === project.id && p.folder === project.folder)) {
      fail('no_project', 'The project was removed while planning.')
    }
    const id = this.deps.missions().store.create(plan)
    return {
      id, status: 'draft', revision: 0, tasks: tasks.length,
      questions: questions.slice(0, MAX_QUESTIONS).map(label),
      note: 'Nothing runs until the person reviews and approves this draft in Dawsha.'
    }
  }
}

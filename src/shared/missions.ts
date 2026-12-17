import { AGENTS } from './agents'
import type { AgentKind } from './types'
import { MISSION_LABEL_CHARS, MISSION_PLAN_CHARS, MISSION_TEXT_CHARS } from './missionLimits'

export interface MissionTask {
  id: string
  title: string
  milestone: string
  repo: string
  paths: string[]
  needs: string[]
  tests: string[]
  minutes: number
  quota: number
  verifyCommand?: string
}
export interface Worker {
  id: string
  provider: AgentKind
  model?: string
}
export interface Plan {
  bases?: Record<string,string>
  title: string
  constraints: string
  tasks: MissionTask[]
  workers: Worker[]
  reserve: number
  retries: number
  parallel: number
  autonomy: 'continuous' | 'step'
  allowSwitch?: boolean
}

export type VerifyStatus = 'pending' | 'passed' | 'failed' | 'error'

export interface MissionDiffFile {
  path: string
  status: string
  patch: string
}
export interface MissionDiff {
  branch: string
  /** The project's current branch, which a merge would change. Empty when HEAD is detached. */
  target: string
  base: string
  checkpoint: string
  stat: string
  files: MissionDiffFile[]
  truncated: boolean
}
export interface MissionMerge {
  branch: string
  target: string
  commit: string
}

export interface MissionView {
  id: string
  revision: number
  status: 'draft' | 'running' | 'paused' | 'complete'
  plan: Plan
  tasks: {
    state: string
    attempts: number
    active: boolean
    orphaned: boolean
    worker?: string
    checkpoint?: string
    branch?: string
    summary?: string
    verifyStatus?: VerifyStatus
    verifyOutput?: string
    mergedAt?: number
  }[]
  waiting?: string
  events: { at:number; action:string }[]
}

export type MissionAction = 'approve' | 'pause' | 'resume' | 'retry' | 'handoff' | 'cancel' | 'recover'

export interface MissionsApi {
  inspect(ids:string[]): Promise<import('./missionPlanning').Inventory[]>
  save(plan:Plan,ids:string[],existingId?:string,revision?:number): Promise<string>
  command(id:string, revision:number, action:MissionAction, taskId?:string, workerId?:string): Promise<void>
  list(): Promise<MissionView[]>
  diff(id:string, taskId:string): Promise<MissionDiff>
  merge(id:string, taskId:string): Promise<MissionMerge>
}

function integer(n: number, min: number, max: number) {
  return Number.isInteger(n) && n >= min && n <= max
}

function label(s: string, max = MISSION_LABEL_CHARS) {
  return typeof s === 'string' && s.trim().length > 0 && s.length <= max && !s.includes('\0')
}

const text = (s: string) => label(s, MISSION_TEXT_CHARS)

export const VERIFY_COMMAND_CHARS = 300

export function validVerifyCommand(command: unknown): command is string {
  return typeof command === 'string' && command.trim().length > 0 && command.length <= VERIFY_COMMAND_CHARS &&
    !/[\0\r\n]/.test(command)
}

export function allowedPath(path: string): boolean {
  return label(path) && path.split('/').every(part =>
    /^[\w.@+-][\w.@+ -]*$/.test(part) && !/[. ]$/.test(part) &&
    !/^(?:\.git|\.env.*|\.npmrc|\.ssh|\.aws|\.netrc|credentials.*|id_rsa|.*\.(?:pem|pfx|key)|(?:con|prn|aux|nul|com\d|lpt\d)(?:\..*)?)$/i.test(part))
}

function uniqueIds(rows: {id:string}[]) {
  const ids = new Set(rows.map(row => row.id))
  if (ids.size !== rows.length || rows.some(row => !label(row.id) || !/^[a-z0-9-]{1,64}$/i.test(row.id))) {
    throw new Error('Use unique alphanumeric identifiers.')
  }
  return ids
}

export function validatePlan(plan: Plan) {
  if (!label(plan.title) || !text(plan.constraints) || !Array.isArray(plan.tasks) ||
      !integer(plan.tasks.length,1,250) || !Array.isArray(plan.workers) ||
      !integer(plan.workers.length,2,16) || !integer(plan.parallel,1,plan.workers.length) ||
      !integer(plan.reserve,0,99) || !integer(plan.retries,0,3) ||
      (plan.allowSwitch !== undefined && typeof plan.allowSwitch !== 'boolean') ||
      !['step','continuous'].includes(plan.autonomy)) throw new Error('Invalid mission settings.')
  if (JSON.stringify(plan).length > MISSION_PLAN_CHARS) throw new Error('This plan is too large. Split it into smaller missions.')
  uniqueIds(plan.workers)
  if (plan.workers.some(w => !(AGENTS as readonly string[]).includes(w.provider))) throw new Error('Unknown provider.')
  const ids = uniqueIds(plan.tasks)
  for (const task of plan.tasks) {
    if (!text(task.title) || ![task.repo,task.milestone].every(s => label(s)) ||
        !Array.isArray(task.paths) || !integer(task.paths.length,1,100) || !task.paths.every(allowedPath) ||
        new Set(task.paths.map(path=>path.toLowerCase())).size !== task.paths.length ||
        !Array.isArray(task.tests) || !integer(task.tests.length,1,50) || !task.tests.every(text) ||
        !integer(task.minutes,1,10080) || !integer(task.quota,1,100-plan.reserve) ||
        (task.verifyCommand !== undefined && !validVerifyCommand(task.verifyCommand)) ||
        !Array.isArray(task.needs) || task.needs.length > ids.size || task.needs.some(id => !ids.has(id))) {
      throw new Error('Check paths, tests, estimates and dependencies.')
    }
  }
  while (ids.size) {
    const ready = plan.tasks.find(t => ids.has(t.id) && t.needs.every(id => !ids.has(id)))
    if (!ready) throw new Error('Circular dependency.')
    ids.delete(ready.id)
  }
}

export function impacted(tasks: MissionTask[], changed: string[]) {
  const affected = new Set(changed)
  let size
  do {
    size = affected.size
    for (const task of tasks) if (task.needs.some(id => affected.has(id))) affected.add(task.id)
  } while (size !== affected.size)
  return tasks.filter(t => affected.has(t.id)).map(t => t.id)
}

// Repository roots must be canonicalized by main before approval.
export function overlaps(a: MissionTask, b: MissionTask) {
  const paths = (t: MissionTask) => t.paths.map(p => (t.repo + '/' + p + '/').replaceAll('\\','/').toLowerCase())
  return paths(a).some(x => paths(b).some(y => x.startsWith(y) || y.startsWith(x)))
}

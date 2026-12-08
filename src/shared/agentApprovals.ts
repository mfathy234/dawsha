import { APPROVAL_TIMEOUT_MS } from './agentControl'
import { AGENT_NAMES } from './agents'
import { normalizePath } from './sessionMatch'
import type { AgentKind } from './types'

export type ApprovalDecision = 'once' | 'always' | 'deny' | 'timeout'
export type ApprovalState = 'pending' | 'once' | 'always' | 'deny' | 'timeout'

export interface ApprovalRequest {
  id: number
  kind: 'open' | 'prompt' | 'read'
  callerPaneId: string
  callerLabel: string
  callerAgent: AgentKind
  targetPaneId: string | null
  targetLabel: string
  targetAgent: AgentKind | null
  cwd?: string
  text?: string
}

export type ApprovalInput = Omit<ApprovalRequest, 'id'>

export function requestTitle(request: Pick<ApprovalRequest, 'kind' | 'callerLabel' | 'targetLabel'>): string {
  if (request.kind === 'open') return `${request.callerLabel} wants to open ${request.targetLabel}`
  if (request.kind === 'read') return `${request.callerLabel} wants to read ${request.targetLabel}'s screen`
  return `${request.callerLabel} wants to send a prompt to ${request.targetLabel}`
}

/** What the Always button allows, in the words of the exact pair or folder it covers. */
export function alwaysLabel(request: ApprovalRequest): string {
  if (request.kind === 'read') return `Always allow ${request.callerLabel} to read ${request.targetLabel}'s screen`
  if (request.kind === 'prompt') return `Always allow ${request.callerLabel} to prompt ${request.targetLabel}`
  const agent = request.targetAgent ? AGENT_NAMES[request.targetAgent] : 'an agent'
  const folder = request.cwd ?? 'its folder'
  return request.text ? `Always allow ${request.callerLabel} to prompt ${agent} in ${folder}` : `Always allow opening ${agent} in ${folder}`
}

export interface ApprovalTimers {
  set(run: () => void, ms: number): unknown
  clear(handle: unknown): void
}

interface Entry {
  request: ApprovalRequest
  state: ApprovalState
  settle: (decision: ApprovalDecision) => void
}

/** Always covers one caller and one thing: a target pane, or an agent kind in a folder. An open that carries a prompt is its own thing. */
const keyOf = (input: Pick<ApprovalInput, 'kind' | 'callerPaneId' | 'targetPaneId' | 'targetAgent' | 'cwd' | 'text'>): string => {
  if (input.kind === 'open') return `${input.callerPaneId}>open${input.text ? '+prompt' : ''}>${input.targetAgent}>${normalizePath(input.cwd ?? '')}`
  return `${input.callerPaneId}>${input.kind}>${input.targetPaneId}`
}

/**
 * What the person is asked, and what they answered. A request waits until answered, or times out. "Always" is remembered
 * for one caller and one target (a pane, or an agent kind in a folder) until Dawsha restarts or agent control is turned off.
 */
export class ApprovalBroker {
  private readonly entries = new Map<number, Entry>()
  private readonly always = new Set<string>()
  private nextId = 1

  constructor(
    private readonly onChange: (pending: readonly ApprovalRequest[]) => void = () => undefined,
    private readonly timers: ApprovalTimers = { set: (run, ms) => setTimeout(run, ms), clear: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>) },
    private readonly timeoutMs: number = APPROVAL_TIMEOUT_MS
  ) {}

  ask(input: ApprovalInput): Promise<ApprovalDecision> {
    if (this.always.has(keyOf(input))) return Promise.resolve('always')
    const request: ApprovalRequest = { ...input, id: this.nextId }
    this.nextId += 1
    return new Promise((resolve) => {
      const handle = this.timers.set(() => this.settle(request.id, 'timeout'), this.timeoutMs)
      this.entries.set(request.id, {
        request,
        state: 'pending',
        settle: (decision) => {
          this.timers.clear(handle)
          resolve(decision)
        }
      })
      this.onChange(this.pending())
    })
  }

  /** The person's answer. A request already settled ignores a second answer. */
  decide(id: number, decision: Exclude<ApprovalDecision, 'timeout'>): boolean {
    return this.settle(id, decision)
  }

  private settle(id: number, decision: ApprovalDecision): boolean {
    const entry = this.entries.get(id)
    if (!entry || entry.state !== 'pending') return false
    entry.state = decision
    if (decision === 'always') this.always.add(keyOf(entry.request))
    this.entries.delete(id)
    entry.settle(decision)
    this.onChange(this.pending())
    return true
  }

  pending(): readonly ApprovalRequest[] {
    return [...this.entries.values()].map((entry) => entry.request)
  }

  pendingFor(callerPaneId: string): readonly ApprovalRequest[] {
    return this.pending().filter((request) => request.callerPaneId === callerPaneId)
  }

  /** A pane that closed can no longer be asked for: its requests are denied. */
  cancelFor(paneId: string): void {
    for (const request of this.pending()) if (request.callerPaneId === paneId || request.targetPaneId === paneId) this.settle(request.id, 'deny')
  }

  reset(): void {
    this.always.clear()
    for (const request of this.pending()) this.settle(request.id, 'deny')
  }
}

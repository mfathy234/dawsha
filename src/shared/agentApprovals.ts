import { APPROVAL_TIMEOUT_MS } from './agentControl'
import type { AgentKind } from './types'

export type ApprovalDecision = 'once' | 'always' | 'deny' | 'timeout'
export type ApprovalState = 'pending' | 'once' | 'always' | 'deny' | 'timeout'

export interface ApprovalRequest {
  id: number
  kind: 'open' | 'prompt'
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
  return request.kind === 'open'
    ? `${request.callerLabel} wants to open ${request.targetLabel}`
    : `${request.callerLabel} wants to send a prompt to ${request.targetLabel}`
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

const keyOf = (input: Pick<ApprovalInput, 'kind' | 'callerPaneId' | 'targetPaneId'>): string =>
  `${input.callerPaneId}>${input.kind === 'open' ? 'open' : input.targetPaneId}`

/**
 * What the person is asked, and what they answered. A request waits until answered, or times out. "Always" is remembered
 * for one caller and target pair until Dawsha restarts or agent control is turned off.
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

import { randomUUID } from 'node:crypto'
import { APPROVAL_TIMEOUT_MS } from '../../shared/agentControl'
import { approvalPolicy, type RequestRisk } from '../../shared/http/policy'
import type { ApprovalAnswer, HttpApproval, HttpSettings, SendRequest } from '../../shared/http/types'

export interface HttpApprovalDeps {
  settings(): HttpSettings
  saveSettings(settings: HttpSettings): Promise<void>
  /** Resolve and mask known secret values before approval previews leave main. */
  mask(text: string): string
}

interface Pending {
  approval: HttpApproval
  environmentId: string | null
  done(allowed: boolean): void
  timer: ReturnType<typeof setTimeout>
}

export class HttpApprovalManager {
  private readonly pending = new Map<string, Pending>()
  private readonly listeners = new Set<(approvals: HttpApproval[]) => void>()

  constructor(private readonly deps: HttpApprovalDeps) {}

  list(): HttpApproval[] {
    return [...this.pending.values()].map(({ approval }) => structuredClone(approval))
  }

  onChange(listener: (approvals: HttpApproval[]) => void): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  private emit(): void {
    for (const listener of this.listeners) listener(this.list())
  }

  authorize(input: SendRequest, environmentName = '', requestName: string | null = null, signal?: AbortSignal, risk?: RequestRisk): Promise<boolean> {
    if (signal?.aborted) return Promise.resolve(false)
    if (input.caller.kind === 'user') return Promise.resolve(true)
    const decision = approvalPolicy(this.deps.settings(), input.request.method, input.environmentId, risk)
    if (decision !== 'ask') return Promise.resolve(decision === 'allow')
    const id = randomUUID()
    const body = input.request.body
    const bodyPreview = body.type === 'raw' ? body.text : body.type === 'none' ? '' : JSON.stringify(body)
    const approval: HttpApproval = {
      id, caller: input.caller, environmentName, method: input.request.method,
      url: this.deps.mask(input.request.url), bodyPreview: this.deps.mask(bodyPreview).slice(0, 20_000), requestName
    }
    return new Promise(done => {
      const abort = (): void => this.finish(id, false)
      const timer = setTimeout(() => this.finish(id, false), APPROVAL_TIMEOUT_MS)
      signal?.addEventListener('abort', abort, { once: true })
      this.pending.set(id, { approval, environmentId: input.environmentId, done: allowed => { signal?.removeEventListener('abort', abort); done(allowed) }, timer })
      this.emit()
    })
  }

  private finish(id: string, allowed: boolean): void {
    const pending = this.pending.get(id)
    if (!pending) return
    clearTimeout(pending.timer)
    this.pending.delete(id)
    pending.done(allowed)
    this.emit()
  }

  async answer(id: string, answer: ApprovalAnswer): Promise<void> {
    const pending = this.pending.get(id)
    if (!pending) return
    if (answer !== 'allow' && answer !== 'deny' && answer !== 'always-env') throw new Error('Invalid approval answer.')
    if (answer === 'always-env' && pending.environmentId) {
      try {
        const settings = this.deps.settings()
        await this.deps.saveSettings({ ...settings, trustedWriteEnvironments: [...new Set([...settings.trustedWriteEnvironments, pending.environmentId])] })
      } catch (error) {
        this.finish(id, false)
        throw error
      }
    }
    this.finish(id, answer !== 'deny' && this.deps.settings().agentAccess !== 'off')
  }

  forgetPane(paneId: string): void {
    for (const [id, pending] of this.pending) if (pending.approval.caller.paneId === paneId) this.finish(id, false)
  }

  dispose(): void {
    for (const id of this.pending.keys()) this.finish(id, false)
    this.listeners.clear()
  }
}

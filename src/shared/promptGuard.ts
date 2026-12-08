import { detectPermissionPrompt } from './permissionPrompt'
import { detectTerminalMenu } from './terminalMenu'
import type { TabAgent } from './types'
import type { DetectionOptions } from './agentRules/types'

export interface PromptCheck {
  label: string
  agent: TabAgent
  tail: string
  state?: string
  enabled?: boolean
  detection?: DetectionOptions
}

/** The same gate is used for drafts, desktop sends and remote messages. Approval answers bypass it. */
export function promptRefusal(check: PromptCheck): string | null {
  if (check.enabled === false || check.agent === 'shell') return null
  if (check.state === 'needs' || check.state === 'blocked' || detectPermissionPrompt(check.tail, check.agent, check.detection?.enhanced, check.detection?.overrides)) {
    return `${check.label} is waiting for your approval; answer it first`
  }
  if (detectTerminalMenu(check.tail)) return `${check.label} is showing a menu; check the pane first`
  return null
}

/** Explicit remote keyboard answers are owner input, unlike an injected prompt or pasted message. */
export function isApprovalAnswerInput(data: string): boolean {
  return /^(?:[1-9ynYN]|\r|\n|\t|\x1b|\x03|\x1b\[(?:[ABCD]|Z))$/.test(data)
}

/** Watches actual submissions only. A short working/blocked transition is sufficient evidence that it started. */
export class PromptStartWatch {
  private readonly pending = new Map<string, ReturnType<typeof setTimeout>>()

  constructor(private readonly notice: (message: string) => void, private readonly enabled: () => boolean = () => true) {}

  submitted(id: string, label: string): void {
    this.cancel(id)
    if (!this.enabled()) return
    const timer = setTimeout(() => {
      this.pending.delete(id)
      if (this.enabled()) this.notice(`${label} did not start; check the pane`)
    }, 5000)
    timer.unref?.()
    this.pending.set(id, timer)
  }

  observe(id: string, state: string): void {
    if (['working', 'busy', 'needs', 'blocked', 'exited', 'gone'].includes(state)) this.cancel(id)
  }

  cancel(id: string): void {
    clearTimeout(this.pending.get(id))
    this.pending.delete(id)
  }

  ids(): string[] {
    return [...this.pending.keys()]
  }
}

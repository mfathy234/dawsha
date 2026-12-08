import { AGENT_NAMES } from '../shared/agents'
import {
  APPROVAL_TIMEOUT_MS,
  CONTROL_OFF_HINT,
  PROMPT_START_MS,
  START_READY_MS,
  WAIT_DEFAULT_MS,
  errorEnvelope,
  parseAgentArgs,
  rateBucketOf,
  type AgentAction,
  type AgentActionKind,
  type Envelope
} from '../shared/agentControl'
import { renderReply } from '../shared/agentControlFormat'
import { RateLimiter } from '../shared/agentControlRate'
import type { CliCommand, CliReply, CliRequest } from '../shared/cli'
import { DAWSHA_SKILL } from '../shared/dawshaSkill'
import type { AgentStatusSettings } from '../shared/settingsSchema'
import type { AgentKind } from '../shared/types'
import { checkStartFolder } from './agentControlFolder'
import type { PaneIdentity, PaneRegistry } from './paneRegistry'

const SLACK_MS = 15_000
const OTHER_LIMIT_MS = 30_000
const BAD_SECRET_LOG_MS = 60_000

export interface AgentControlDeps {
  settings(): { agentStatus: AgentStatusSettings; projects: readonly { folder: string }[] }
  panes: PaneRegistry
  /** Runs the command in the window, which owns the panes; resolves with the reply as a JSON envelope. */
  forward(command: CliCommand, limitMs: number): Promise<CliReply>
  log(message: string, kind: 'info' | 'error'): void
  now?(): number
  limiter?: RateLimiter
}

const ALLOWED_KEY: Record<AgentKind, 'agentControlClaude' | 'agentControlCodex' | 'agentControlGemini'> = {
  claude: 'agentControlClaude',
  codex: 'agentControlCodex',
  gemini: 'agentControlGemini'
}

/** The longest a command can honestly take: the person's answer, then the agent's start or the wait itself. */
export function forwardLimit(action: AgentAction): number {
  if (action.kind === 'start') return APPROVAL_TIMEOUT_MS + START_READY_MS + SLACK_MS
  if (action.kind === 'prompt') return APPROVAL_TIMEOUT_MS + PROMPT_START_MS + (action.wait ? (action.timeoutMs ?? WAIT_DEFAULT_MS) : 0) + SLACK_MS
  if (action.kind === 'wait') return (action.timeoutMs ?? WAIT_DEFAULT_MS) + SLACK_MS
  return OTHER_LIMIT_MS
}

export class AgentControl {
  private readonly limiter: RateLimiter
  private lastBadSecretLog = Number.NEGATIVE_INFINITY

  constructor(private readonly deps: AgentControlDeps) {
    this.limiter = deps.limiter ?? new RateLimiter()
  }

  /** A pane that closed no longer counts against the rate limits. */
  forgetPane(paneId: string): void {
    this.limiter.forget(paneId)
  }

  private reply(kind: AgentActionKind | null, envelope: Envelope, tty: boolean): CliReply {
    return { ok: envelope.ok, exit: envelope.ok ? 0 : 1, out: renderReply(kind, envelope, tty) }
  }

  private callerAllowed(caller: PaneIdentity, settings: AgentStatusSettings): boolean {
    return caller.agent !== 'shell' && settings[ALLOWED_KEY[caller.agent]] === true
  }

  private logRefusal(caller: PaneIdentity, what: string): void {
    this.deps.log(`${AGENT_NAMES[caller.agent]} pane ${caller.paneId}: ${what}`, 'info')
  }

  private noteBadSecret(): void {
    const now = (this.deps.now ?? Date.now)()
    if (now - this.lastBadSecretLog < BAD_SECRET_LOG_MS) return
    this.lastBadSecretLog = now
    this.deps.log('A dawsha agent request with a wrong pane secret was refused.', 'error')
  }

  /** Every request passes: control on, a live pane with its secret, an allowed agent, valid arguments, and the rate limit. */
  async handle(request: CliRequest): Promise<CliReply> {
    const tty = request.tty === true
    const settings = this.deps.settings()
    if (!settings.agentStatus.agentControl) return this.reply(null, errorEnvelope('agent_control_off', CONTROL_OFF_HINT), tty)
    const caller = this.deps.panes.authenticate(request.pane?.id, request.pane?.token)
    if (!caller) {
      this.noteBadSecret()
      return this.reply(null, errorEnvelope('unauthorized', 'Run this from a pane Dawsha started (DAWSHA_ENV=1); this request has no valid pane id and secret.'), tty)
    }
    if (!this.callerAllowed(caller, settings.agentStatus)) {
      this.logRefusal(caller, 'is not allowed to control Dawsha')
      return this.reply(null, errorEnvelope('agent_not_allowed', `${AGENT_NAMES[caller.agent]} is not allowed to control Dawsha. The person can allow it in Settings > Agent status.`), tty)
    }
    const parsed = parseAgentArgs(request.args.slice(1))
    if (!parsed.ok) return this.reply(null, { ok: false, error: parsed.error }, tty)
    return this.run(parsed.action, caller, request, settings, tty)
  }

  private async run(action: AgentAction, caller: PaneIdentity, request: CliRequest, settings: ReturnType<AgentControlDeps['settings']>, tty: boolean): Promise<CliReply> {
    if (action.kind === 'skill') return this.reply('skill', { ok: true, result: DAWSHA_SKILL }, tty)
    const limit = this.limiter.take(caller.paneId, rateBucketOf(action), (this.deps.now ?? Date.now)())
    if (!limit.ok) {
      this.logRefusal(caller, `${action.kind} was slowed down (too many requests)`)
      return this.reply(action.kind, errorEnvelope('rate_limited', `Too many ${action.kind} requests from this pane. Try again in ${Math.ceil(limit.retryAfterMs / 1000)} s.`), tty)
    }
    let prepared = action
    if (action.kind === 'start') {
      const folder = checkStartFolder(action.cwd, request.cwd, caller.cwd, settings.projects.map((project) => project.folder))
      if (!folder.ok) {
        this.logRefusal(caller, `start was refused: ${folder.message}`)
        return this.reply('start', errorEnvelope('invalid_cwd', folder.message), tty)
      }
      prepared = { ...action, cwd: folder.cwd }
    }
    const answer = await this.deps.forward({ kind: 'agent-control', caller: { paneId: caller.paneId, ptyId: caller.ptyId, agent: caller.agent as AgentKind, cwd: caller.cwd }, action: prepared }, forwardLimit(prepared))
    return this.reply(action.kind, this.envelopeOf(answer), tty)
  }

  private envelopeOf(answer: CliReply): Envelope {
    try {
      const value = JSON.parse(answer.out) as Envelope
      if (typeof value === 'object' && value !== null && typeof value.ok === 'boolean') return value
    } catch { /* an unreadable answer is reported below */ }
    return errorEnvelope('dawsha_unavailable', answer.out.replace(/^dawsha:\s*/, '') || 'Dawsha did not answer.')
  }
}

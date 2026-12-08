import { agentReady } from './agentReady'
import { PROMPT_START_MS, START_READY_MS, WAIT_DEFAULT_MS, errorEnvelope, okEnvelope, type Envelope, type WaitTarget } from './agentControl'

export const POLL_MS = 250

export interface Clock {
  now(): number
  sleep(ms: number): Promise<void>
}

export type ReadState = 'working' | 'needs' | 'done' | 'idle' | 'exited' | 'gone'

const finished = (state: ReadState): boolean => state === 'idle' || state === 'done'

const stateText = (state: ReadState): string => (state === 'needs' ? 'waiting for approval' : state)

/** Waits until the session reaches the state, polling. Idle and done both mean the agent finished its turn. */
export async function waitForState(read: () => ReadState, until: WaitTarget, timeoutMs: number | undefined, clock: Clock): Promise<Envelope> {
  const limit = timeoutMs ?? WAIT_DEFAULT_MS
  const deadline = clock.now() + limit
  for (;;) {
    const state = read()
    if (state === 'gone') return errorEnvelope('not_found', 'That session is gone.')
    if (until === 'blocked' ? state === 'needs' : finished(state)) return okEnvelope({ state })
    if (state === 'exited') return errorEnvelope('agent_exited', 'That session has exited.')
    if (until !== 'blocked' && state === 'needs') return okEnvelope({ state })
    if (clock.now() >= deadline) return errorEnvelope('timeout', `Still ${stateText(state)} after ${Math.round(limit / 1000)} s. Read the screen with dawsha agent read before you retry.`)
    await clock.sleep(POLL_MS)
  }
}

export interface PromptDeps {
  /** Why the guard refuses the text now, or null. */
  refusal(): string | null
  send(): void
  /** Whether the agent took the prompt: working or asking, judged from what it did after the prompt was sent. */
  started(): ReadState
  /** The session's state now. */
  read(): ReadState
}

export interface PromptOptions {
  wait: boolean
  timeoutMs?: number
}

async function untilStarted(read: () => ReadState, clock: Clock): Promise<ReadState | 'stalled'> {
  const deadline = clock.now() + PROMPT_START_MS
  for (;;) {
    const state = read()
    if (state === 'working' || state === 'needs' || state === 'exited' || state === 'gone') return state
    if (clock.now() >= deadline) return 'stalled'
    await clock.sleep(POLL_MS)
  }
}

/** Types the prompt through the guard, checks that the agent started, and with `wait` returns when it finishes or is blocked. */
export async function runPromptFlow(deps: PromptDeps, options: PromptOptions, clock: Clock): Promise<Envelope> {
  const refusal = deps.refusal()
  if (refusal) return errorEnvelope('agent_blocked', refusal)
  deps.send()
  const started = await untilStarted(deps.started, clock)
  if (started === 'gone') return errorEnvelope('not_found', 'That session is gone.')
  if (started === 'exited') return errorEnvelope('agent_exited', 'That session exited.')
  if (started === 'stalled') return errorEnvelope('agent_prompt_stalled', `The agent did not start working within ${PROMPT_START_MS / 1000} s. Read the screen with dawsha agent read before you retry.`)
  if (!options.wait) return okEnvelope({ sent: true, state: started })
  const outcome = await waitForState(deps.read, 'idle', options.timeoutMs, clock)
  return outcome.ok ? okEnvelope({ sent: true, ...(outcome.result as object) }) : outcome
}

export interface StartReading {
  state: ReadState
  tail: string
  running: boolean
}

export interface StartOptions {
  hasPrompt: boolean
  timeoutMs?: number
}

/** After a pane is opened: ready once the agent shows its input box (or is already working on a first prompt). */
export async function waitUntilReady(id: string, read: () => StartReading, options: StartOptions, clock: Clock): Promise<Envelope> {
  const limit = options.timeoutMs ?? START_READY_MS
  const deadline = clock.now() + limit
  for (;;) {
    const reading = read()
    if (reading.state === 'gone' || reading.state === 'exited') return errorEnvelope('agent_not_ready', `The agent in pane ${id} exited while starting.`)
    if (reading.state === 'needs') return errorEnvelope('agent_not_ready', `The agent in pane ${id} is blocked at startup and waits for the person to answer it.`)
    if (reading.running && (reading.state === 'working' ? options.hasPrompt || agentReady(reading.tail) : agentReady(reading.tail))) return okEnvelope({ id })
    if (clock.now() >= deadline) return errorEnvelope('agent_not_ready', `The agent in pane ${id} was not ready after ${Math.round(limit / 1000)} s.`)
    await clock.sleep(POLL_MS)
  }
}

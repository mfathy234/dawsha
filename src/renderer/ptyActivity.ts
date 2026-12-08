import { GEMINI_BUSY_MS } from '../shared/geminiSession'
import { store } from './state'
import { explainDetection } from '../shared/agentRules/engine'
import type { Detection } from '../shared/agentRules/types'
import type { TabAgent } from '../shared/types'
import { detectionOptions } from './agentDetection'

const TICK_MS = 500
const lastOutput = new Map<string, number>()
const titles = new Map<string, string>()
const screens = new Map<string, string>()
let lastTick = 0
let settleTimer: number | undefined

export const lastOutputAt = (id: string): number | undefined => lastOutput.get(id)

export const titleOf = (id: string): string => titles.get(id) ?? ''
export const activityDetection = (id: string, agent: TabAgent): Detection | null =>
  explainDetection(agent, { title: titleOf(id), text: screens.get(id) ?? '' }, detectionOptions())

export function noteTitle(id: string, title: string): void {
  if (titles.get(id) === title) return
  titles.set(id, title)
  store.patch({ now: Date.now() })
}

export function noteScreen(id: string, text: string): void {
  if (screens.get(id) === text) return
  screens.set(id, text)
  store.patch({ now: Date.now() })
}

export function noteOutput(id: string): void {
  const now = Date.now()
  lastOutput.set(id, now)
  if (now - lastTick >= TICK_MS) {
    lastTick = now
    store.patch({ now })
  }
  window.clearTimeout(settleTimer)
  settleTimer = window.setTimeout(() => store.patch({ now: Date.now() }), GEMINI_BUSY_MS + 100)
}

export function forgetOutput(id: string): void {
  lastOutput.delete(id)
  titles.delete(id)
  screens.delete(id)
}

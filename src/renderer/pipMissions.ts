import { api } from './api'
import { logPipEvent } from './pipState'
import { store } from './state'

const POLL_MS = 30_000
let timer: number | undefined
let known: Map<string, string> | null = null

async function poll(): Promise<void> {
  try {
    const missions = await api.missions.list()
    const next = new Map(missions.map((mission) => [mission.id, mission.status]))
    if (known) for (const mission of missions) if (mission.status === 'complete' && known.get(mission.id) !== undefined && known.get(mission.id) !== 'complete') logPipEvent({ type: 'mission', at: Date.now(), name: mission.plan.title })
    known = next
  } catch { /* missions are optional: stay quiet */ }
}

/** Watches for a mission that reaches "complete" so Pip can cheer. Runs only while the companion is on and celebrating. */
export function syncMissionWatch(): void {
  const { enabled, celebrates } = store.state.settings.companion
  const want = enabled && celebrates
  if (want && timer === undefined) { void poll(); timer = window.setInterval(() => void poll(), POLL_MS) }
  if (!want && timer !== undefined) { window.clearInterval(timer); timer = undefined; known = null }
}

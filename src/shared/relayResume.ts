import type { ResumeSession } from './types'
import type { RelayRecord } from './relay'

/** A relay's sessions in the Resume list become one entry named after the relay; every other session is left as it is. */
export function collapseRelaySessions(sessions: readonly ResumeSession[], relays: readonly RelayRecord[]): ResumeSession[] {
  const owner = new Map<string, RelayRecord>()
  for (const relay of relays) for (const leg of relay.legs) if (leg.sessionId) owner.set(`${leg.agent}:${leg.sessionId}`, relay)
  if (owner.size === 0) return [...sessions]
  const groups = new Map<string, ResumeSession[]>()
  const out: ResumeSession[] = []
  for (const session of sessions) {
    const relay = owner.get(`${session.agent}:${session.id}`)
    if (!relay) {
      out.push(session)
      continue
    }
    const group = groups.get(relay.id)
    if (group) group.push(session)
    else {
      const first = [session]
      groups.set(relay.id, first)
      out.push({ ...session, relayId: relay.id })
    }
  }
  return out.map((session) => {
    const relay = session.relayId ? relays.find((item) => item.id === session.relayId) : undefined
    const group = relay ? groups.get(relay.id) : undefined
    if (!relay || !group) return session
    const newest = group.reduce((best, item) => (item.modifiedAt > best.modifiedAt ? item : best), group[0])
    return {
      ...newest,
      relayId: relay.id,
      title: relay.title,
      startedAt: Math.min(...group.map((item) => item.startedAt)),
      messageCount: group.reduce((total, item) => total + item.messageCount, 0)
    }
  })
}

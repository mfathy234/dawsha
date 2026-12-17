import type { ChatReadRequest } from '../../shared/chatLog'
import type { RelayRecord } from '../../shared/relay'
import { mergeRelayThread, type AgentLogs } from '../../shared/relayThread'
import type { AgentKind } from '../../shared/types'
import { ChatFeed, LOADING, type FeedPace, type FeedSnapshot } from './chatFeed'

export interface RelaySource {
  /** The relay's stretches, in order. */
  legs: RelayRecord['legs']
  /** The CLI session of each agent that has joined and whose id is known. */
  sessions: Readonly<Partial<Record<AgentKind, string>>>
  active: AgentKind
  folder: string
}

const merged = (snapshots: ReadonlyMap<AgentKind, FeedSnapshot>, source: RelaySource): FeedSnapshot => {
  const logs: AgentLogs = {}
  let earlier = 0
  for (const [agent, snapshot] of snapshots) {
    logs[agent] = snapshot.items
    earlier += snapshot.earlier
  }
  const active = snapshots.get(source.active)
  const states = [...snapshots.values()].map((snapshot) => snapshot.state)
  const state = active?.state === 'failed' ? 'failed' : states.length > 0 && states.every((value) => value === 'loading') ? 'loading' : 'ok'
  const { items, limited } = mergeRelayThread(source, logs)
  return { state: state === 'ok' && items.length === 0 ? 'empty' : state, items, earlier, reason: active?.reason ?? '', background: active?.background ?? [], limited }
}

/**
 * Reads a pane's log on a timer. A normal session is one log; a relay chat is one log per agent that joined, merged into
 * one thread. Either way the pane sees one snapshot.
 */
export class ThreadFeed {
  private readonly single: ChatFeed
  private readonly feeds = new Map<AgentKind, ChatFeed>()
  private readonly snapshots = new Map<AgentKind, FeedSnapshot>()
  private source: RelaySource | null = null
  private pace: FeedPace = 'idle'

  constructor(private readonly onChange: (snapshot: FeedSnapshot) => void, private readonly onScreen: () => boolean = () => true) {
    this.single = new ChatFeed(onChange, onScreen)
  }

  get running(): boolean {
    return this.single.running || this.feeds.size > 0 || this.source !== null
  }

  start(request: ChatReadRequest, source?: RelaySource): void {
    if (!source) {
      this.stopRelay()
      this.single.start(request)
      return
    }
    this.single.stop()
    this.source = source
    const wanted = new Set(Object.keys(source.sessions) as AgentKind[])
    for (const agent of [...this.feeds.keys()]) if (!wanted.has(agent)) this.drop(agent)
    for (const agent of wanted) {
      const sessionId = source.sessions[agent]
      if (!sessionId) continue
      let feed = this.feeds.get(agent)
      if (!feed) {
        feed = new ChatFeed((snapshot) => {
          this.snapshots.set(agent, snapshot)
          this.publish()
        }, this.onScreen)
        feed.setPace(this.pace)
        this.feeds.set(agent, feed)
      }
      feed.start({ agent, sessionId, folder: source.folder })
    }
    this.publish()
  }

  stop(): void {
    this.single.stop()
    this.stopRelay()
  }

  setPace(pace: FeedPace): void {
    this.pace = pace
    this.single.setPace(pace)
    for (const feed of this.feeds.values()) feed.setPace(pace)
  }

  nudge(): void {
    this.single.nudge()
    for (const feed of this.feeds.values()) feed.nudge()
  }

  private drop(agent: AgentKind): void {
    this.feeds.get(agent)?.stop()
    this.feeds.delete(agent)
    this.snapshots.delete(agent)
  }

  private stopRelay(): void {
    for (const agent of [...this.feeds.keys()]) this.drop(agent)
    this.source = null
  }

  private publish(): void {
    if (this.source) this.onChange(this.snapshots.size === 0 && this.feeds.size > 0 ? LOADING : merged(this.snapshots, this.source))
  }
}

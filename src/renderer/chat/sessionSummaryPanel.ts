import type { ChatReadRequest } from '../../shared/chatLog'
import { buildSessionSummary, shortPath, type SessionSummary, type SummaryTurn } from '../../shared/sessionSummary'
import type { TabAgent } from '../../shared/types'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { ChatFeed, LOADING, type FeedSnapshot } from './chatFeed'
import './sessionSummary.css'

export const SUMMARY_TURNS_PAGE = 50

export interface SummarySession {
  agent: TabAgent
  sessionId: string | null
  folder: string
  title: string
}

export interface SummaryHost {
  session(): SummarySession | null
  /** The panel closed: put the cursor back in the terminal. */
  backToTerminal(): void
  /** Whether the pane is on screen, so a hidden pane does not read its log. */
  onScreen(): boolean
}

const plural = (count: number, one: string, many: string): string => `${count} ${count === 1 ? one : many}`

/** A panel over the pane's terminal that sums the session up from its chat log: each prompt, the start of the answer, files changed, commands run. */
export class SessionSummaryPanel {
  readonly el = h('div', { class: 'session-summary', role: 'region', 'aria-label': 'Session summary', tabindex: '-1', hidden: true })
  private readonly feed: ChatFeed
  private snapshot: FeedSnapshot = LOADING
  private shown = SUMMARY_TURNS_PAGE
  private summary: SessionSummary | null = null

  constructor(private readonly host: SummaryHost) {
    this.feed = new ChatFeed((snapshot) => {
      this.snapshot = snapshot
      this.summary = snapshot.state === 'ok' ? buildSessionSummary(snapshot.items) : null
      this.render()
    }, () => host.onScreen())
    this.el.addEventListener('keydown', (event) => this.onKey(event))
  }

  get isOpen(): boolean {
    return !this.el.hidden
  }

  toggle(): void {
    if (this.isOpen) this.close()
    else this.open()
  }

  open(): void {
    if (this.isOpen) return
    this.shown = SUMMARY_TURNS_PAGE
    this.snapshot = LOADING
    this.summary = null
    this.el.hidden = false
    this.render()
    this.el.focus({ preventScroll: true })
    this.start()
  }

  close(): void {
    if (!this.isOpen) return
    this.feed.stop()
    this.el.hidden = true
    this.el.replaceChildren()
    this.host.backToTerminal()
  }

  dispose(): void {
    this.feed.stop()
    this.el.remove()
  }

  private start(): void {
    const session = this.host.session()
    if (!session?.sessionId) {
      this.snapshot = { ...LOADING, state: 'empty' }
      this.render()
      return
    }
    const request: ChatReadRequest = { agent: session.agent, sessionId: session.sessionId, folder: session.folder }
    this.feed.start(request)
  }

  private onKey(event: KeyboardEvent): void {
    if (event.key !== 'Escape' || event.isComposing) return
    event.preventDefault()
    event.stopPropagation()
    this.close()
  }

  private render(): void {
    if (!this.isOpen) return
    const scroll = this.el.querySelector('.ss-list')?.scrollTop ?? 0
    this.el.replaceChildren(this.header(), this.body())
    const list = this.el.querySelector('.ss-list')
    if (list) list.scrollTop = scroll
  }

  private header(): HTMLElement {
    const title = this.host.session()?.title ?? 'Session'
    const counts = this.summary
      ? [
          plural(this.summary.turns.length, 'turn', 'turns'),
          plural(this.summary.fileCount, 'file changed', 'files changed'),
          plural(this.summary.commandCount, 'command', 'commands')
        ].join(' · ')
      : ''
    const close = h('button', { class: 'btn ghost small ss-close', type: 'button', 'aria-label': 'Close session summary', onClick: () => this.close() }, icon(ICONS.close))
    return h('div', { class: 'ss-head' },
      h('div', { class: 'ss-heading' }, h('span', { class: 'ss-title', dir: 'auto' }, title), counts ? h('span', { class: 'ss-counts' }, counts) : null),
      h('span', { class: 'ss-hint' }, 'Esc to close'),
      close)
  }

  private body(): HTMLElement {
    const note = this.note()
    if (note) return h('div', { class: 'ss-list' }, h('p', { class: 'ss-note', role: 'status' }, note))
    const turns = this.summary?.turns ?? []
    const visible = turns.slice(Math.max(0, turns.length - this.shown))
    const hidden = turns.length - visible.length
    const earlierLog = this.snapshot.earlier
    const more = hidden > 0
      ? h('button', { class: 'btn ghost small ss-more', type: 'button', onClick: () => this.showEarlier() }, `Show ${Math.min(hidden, SUMMARY_TURNS_PAGE)} earlier (${hidden} not shown)`)
      : null
    const cut = hidden === 0 && earlierLog > 0 ? h('p', { class: 'ss-note' }, 'Older messages are not kept in this view.') : null
    return h('div', { class: 'ss-list' }, more, cut, ...visible.map((turn) => this.turn(turn)))
  }

  private note(): string {
    if (!this.host.session()?.sessionId) return 'This session has no log yet. Send a message and the summary will fill in.'
    if (this.snapshot.state === 'loading') return 'Reading the session…'
    if (this.snapshot.state === 'failed') return 'Could not read this session. It will try again in a moment.'
    if (this.summary === null || this.summary.turns.length === 0) return 'Nothing to summarise yet.'
    return ''
  }

  private showEarlier(): void {
    this.shown += SUMMARY_TURNS_PAGE
    this.render()
  }

  private turn(turn: SummaryTurn): HTMLElement {
    const parts: (HTMLElement | null)[] = [
      turn.prompt ? h('p', { class: 'ss-prompt', dir: 'auto' }, turn.prompt) : null,
      turn.gist ? h('p', { class: 'ss-gist', dir: 'auto' }, turn.gist) : null,
      turn.files.length > 0 ? this.chips('Changed', turn.files.map((file) => h('span', { class: 'ss-file', title: file }, shortPath(file)))) : null,
      turn.commands.length > 0 ? this.chips('Ran', turn.commands.map((command) => h('code', { class: 'ss-command', title: command }, command))) : null
    ]
    return h('section', { class: 'ss-turn' }, ...parts)
  }

  private chips(label: string, items: HTMLElement[]): HTMLElement {
    return h('div', { class: 'ss-group' }, h('span', { class: 'ss-label' }, label), h('div', { class: 'ss-items' }, ...items))
  }
}

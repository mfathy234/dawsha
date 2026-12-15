import type { DevPort } from '../../shared/devPorts'
import { api } from '../api'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { getTerminal } from '../terminals'

type LinkedFile = { id: string; name: string }
const key = (p: DevPort) => [p.pid, p.startedAt, p.name].join('/')

/** Attachments live only for this window and belong to the process, including its other ports. */
export class ServiceFeed {
  private readonly files = new Map<string, LinkedFile>()
  private ticket = 0
  private timer?: number
  private paused = false
  private followingHttp = false
  private followingContainer = false
  private cursor: number | null = null
  private offset: number | null = null
  private tail: string[] = []
  private get external() {
    return !!this.port && !this.port.tabId && !this.file && !this.port.run
  }

  refreshNow(): void {
    if (this.visible && !this.paused) this.restart()
  }
  private visible = false
  private readonly reset = h('button', { type: 'button', class: 'btn ghost small', onClick: () => this.projectOutput() }, icon(ICONS.history), 'Project output')
  private readonly label = h('span', { class: 'svc-log-context' })
  private readonly detail = h('span', { class: 'svc-log-kind' })
  private readonly attach = h('button', { type: 'button', class: 'btn ghost small', onClick: () => void this.choose() })
  private readonly detach = h('button', { type: 'button', class: 'btn ghost small', onClick: () => this.unlink() }, 'Detach')
  private readonly pause = h('button', { type: 'button', class: 'btn ghost small', onClick: () => this.toggle() })
  readonly el = h('div', { class: 'svc-feed' }, icon(ICONS.reading), h('strong', {}, 'Logs'), this.label, this.detail, this.reset, this.pause, this.attach, this.detach)
  port?: DevPort
  container?: { id: string; name: string }
  output = ''
  message = ''

  constructor(private readonly changed: () => void, private readonly projectOutput: () => void) { this.header() }

  get file() { return this.port && this.files.get(key(this.port)) }
  get custom() { return !!this.container || (!!this.port && (!!this.file || !this.port.run)) }

  select(port?: DevPort, container?: { id: string; name: string }): void {
    this.endHttp()
    this.container = container
    this.port = port
    this.paused = false
    this.output = ''
    this.message = ''
    this.restart()
  }

  show(visible: boolean): void {
    if (this.visible === visible) return
    if (!visible) this.endHttp()
    this.visible = visible
    this.restart()
  }

  private endHttp(): void {
    if (this.followingHttp) void api.stopLiveRequests()
    if (this.followingContainer) void api.stopContainerFollow()
    this.followingHttp = this.followingContainer = false
  }

  /** Adds the lines that arrived and keeps the newest 400; a reset replaces what the pane had. */
  private take(chunk: string, reset: boolean): string {
    if (reset) this.tail = []
    if (chunk) this.tail.push(...chunk.split(/\r?\n/).filter((line) => line !== ''))
    if (this.tail.length > 400) this.tail.splice(0, this.tail.length - 400)
    return this.tail.join('\n')
  }

  private header(): void {
    const p = this.port
    const file = this.file
    this.label.textContent = p ? p.name + ' :' + p.port : 'Project output'
    this.detail.textContent = file ? file.name : p?.run ? p.run.name : p?.tabId ? 'Terminal output' : p ? 'External process' : ''
    this.detail.title = this.detail.textContent
    if (this.container) {
      this.label.textContent = this.container.name
      this.detail.textContent = 'Docker · Latest 250 lines'
      this.detail.title = this.detail.textContent
    }
    this.reset.hidden = !p && !this.container
    this.attach.hidden = !p
    this.attach.replaceChildren(icon(ICONS.folder), file ? 'Change file' : 'Attach log file')
    this.detach.hidden = !file
    this.pause.hidden = !(this.container || file || (p?.tabId && !p.run))
    this.pause.replaceChildren(icon(this.paused ? ICONS.play : ICONS.pause), this.paused ? 'Resume' : 'Pause')
  }

  private toggle(): void {
    this.paused = !this.paused
    this.restart()
  }

  private async choose(): Promise<void> {
    const port = this.port
    if (!port) return
    try {
      const file = await api.pickServiceLog(port.pid, port.port)
      if (!file) return
      if (this.port !== port || !this.visible) return api.releaseServiceLog(file.id)
      this.release(port)
      this.files.set(key(port), file)
      if (this.files.size > 32) this.files.delete([...this.files.keys()][0])
      this.select(port)
    } catch {
      if (this.port === port) {
        this.message = 'Could not open the selected file.'
        this.changed()
      }
    }
  }

  private release(port: DevPort): void {
    const existing = this.files.get(key(port))
    if (existing) void api.releaseServiceLog(existing.id)
    this.files.delete(key(port))
  }

  private unlink(): void {
    if (!this.port) return
    this.release(this.port)
    this.select(this.port)
  }

  private restart(): void {
    window.clearTimeout(this.timer)
    const ticket = ++this.ticket
    this.cursor = this.offset = null
    this.tail = []
    this.header()
    if (!this.visible || this.paused) return
    if (this.external && !this.output) this.message = 'Checking for live HTTP requests…'
    this.changed()
    if (this.custom) void this.refresh(ticket)
  }

  private async refresh(ticket: number): Promise<void> {
    const p = this.port
    if ((!p && !this.container) || ticket !== this.ticket) return
    if (!document.hidden) {
      let output = ''
      let message = ''
      try {
        if (this.container) {
          this.followingContainer = true
          const data = await api.containerFollow(this.container.id, this.cursor)
          if (ticket !== this.ticket) return
          output = this.take(data.output, this.cursor !== null && data.cursor < this.cursor ? true : this.cursor === null)
          this.cursor = data.cursor
          message = data.error || (data.closed && !output.trim() ? 'This container has no output.' : !output.trim() ? 'No output from this container yet. Listening for new lines…' : '')
        } else if (this.file) {
          const data = await api.readServiceLogFrom(this.file.id, this.offset)
          if (ticket !== this.ticket) return
          output = this.take(data.output, data.reset)
          if (!data.error) this.offset = data.offset
          message = data.error ?? ''
        } else if (p?.tabId) {
          output = getTerminal(p.tabId)?.tailText(400) ?? ''
        } else if (p) {
          this.followingHttp = true
          const result = await api.liveRequests(p.pid, p.port, p.startedAt ?? 0)
          if (ticket !== this.ticket) return
          this.detail.textContent = result.active ? 'Live HTTP · ASP.NET' : 'External process'
          this.detail.title = this.detail.textContent
          output = result.output
          if (result.closed) {
            this.output = ''
            this.message = output ? 'HTTP feed disconnected. Refresh to reconnect.'
              : 'Live HTTP diagnostics unavailable. Refresh to retry, attach a log file, or open Containers for Docker output.'
            this.changed()
            return
          }
          if (!output) message = result.active ? 'Listening for new HTTP requests. Send a request to this port.' : 'Starting live HTTP diagnostics…'
        }
      } catch { message = 'Log unavailable. Retrying…' }
      if (ticket !== this.ticket) return
      if (this.output !== output || this.message !== message) {
        this.output = output
        this.message = message
        this.changed()
      }
    }
    this.timer = window.setTimeout(() => void this.refresh(ticket), this.container ? 1500 : 1500)
  }
}

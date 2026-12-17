import { api } from '../../api'
import { PROFILER_TOOLS, type HeapInfo, type ProfilerProcess, type ProfilerStatus, type ProfilerToolName, type TraceInfo } from '../../../shared/profilerIpc'
import type { FlameData } from '../../../shared/speedscope'
import type { HeapDiff } from '../../../shared/gcdumpReport'
import { confirmDialog } from '../../components/dialogs'
import { selectMenu, syncSelectMenu } from '../../components/selectMenu'
import { toast } from '../../components/toast'
import { h } from '../../dom'
import type { SideView, SideViewHost } from '../sideViewRegistry'
import { mountProfilerStage } from './stageMount'
import { breakable } from '../breakable'
import { CountersView } from './countersView'
import { FlameView } from './flameView'
import { clock, elapsed } from './format'
import { HeapView } from './heapView'
import { HotView } from './hotView'
import { askAgentAboutProfile } from './profilerAgent'
import { profilerPromptFor } from '../../../shared/agentHandoff'
import './profiler.css'

type Tab = 'counters' | 'flame' | 'hot' | 'heap'
const TABS: ReadonlyArray<{ id: Tab; label: string }> = [{ id: 'counters', label: 'Counters' }, { id: 'flame', label: 'Flame graph' }, { id: 'hot', label: 'Hot spots' }, { id: 'heap', label: 'Heap diff' }]
const POLL_MS = 1000

/**
 * The Profiler: a left-column tab to pick a .NET process and its recent traces and snapshots, and a document-style view over the editor
 * with live counters, the flame graph, hot spots and the heap diff. Nothing runs unless that view is open and the window is visible.
 */
export class ProfilerPane implements SideView {
  readonly id = 'profiler'
  readonly label = 'Profiler'
  readonly el = h('div', { class: 'files-profiler', id: 'files-profiler', hidden: true })
  private readonly stage = h('div', { class: 'prof-stage', id: 'files-prof-stage' })
  private readonly stageTitle = h('h1', { id: 'files-prof-title' }, 'Profiler')
  private readonly stageSub = h('p', { class: 'prof-muted', id: 'files-prof-sub' })
  private readonly ask = h('button', { class: 'btn small', type: 'button', id: 'files-prof-ask', title: 'Add what is on screen to a session prompt', disabled: true, onClick: () => this.askAgent() }, 'Ask agent')
  private heapDiff: HeapDiff | null = null
  private readonly recCard = h('div', { class: 'prof-rec-card', id: 'files-prof-reccard', hidden: true })
  private unmount: (() => void) | null = null
  private readonly target = h('select', { class: 'files-tool-select', id: 'files-prof-target', 'aria-label': 'Process to profile', onChange: () => this.onTarget() })
  private readonly notice = h('div', { class: 'prof-notice', id: 'files-prof-notice' })
  private readonly bar = h('div', { class: 'prof-bar' })
  private readonly side = h('div', { class: 'prof-side', id: 'files-prof-side' })
  private readonly tabs = h('div', { class: 'prof-tabs', role: 'tablist', 'aria-label': 'Profiler views' })
  private readonly message = h('div', { class: 'prof-muted prof-pad', id: 'files-prof-message' })
  private readonly counters = new CountersView()
  private readonly flame = new FlameView({ source: (frame) => void this.openSource(frame) })
  private readonly hot = new HotView((frame) => void this.openSource(frame))
  private readonly heap = new HeapView({ take: () => void this.takeHeap(), compare: (before, after) => void this.compare(before, after) })
  private readonly body = h('div', { class: 'prof-body' })
  private status: ProfilerStatus | null = null
  private processes: ProfilerProcess[] = []
  private traces: TraceInfo[] = []
  private heaps: HeapInfo[] = []
  private flameData: FlameData | null = null
  private openId = ''
  private tab: Tab = 'counters'
  private active = false
  private filesVisible = true
  private loadedFolder: string | null = null
  private loading = false
  private pid = 0
  private paused = false
  private counting = false
  private seq = 0
  private pollTimer = 0
  private clockTimer = 0
  private busy = ''
  private readonly onVisibility = (): void => this.visibilityChanged()
  private observer: ResizeObserver | null = null

  constructor(private readonly host: SideViewHost) {
    this.counters.pause.addEventListener('click', () => this.togglePause())
    this.stage.append(
      h('div', { class: 'prof-stage-head' }, h('div', { class: 'prof-stage-titles' }, this.stageTitle, this.stageSub), this.ask, h('button', { class: 'btn small', type: 'button', id: 'files-prof-close', onClick: () => this.closeStage() }, 'Close')),
      this.tabs, this.message, this.recCard, this.body)
    this.el.append(h('div', { class: 'sh prof-sh' }, h('b', {}, 'Profiler')), this.bar, this.notice, this.side)
    this.body.append(this.counters.el, this.flame.el, this.hot.el, this.heap.el)
    this.renderAll()
  }

  activate(active: boolean): void {
    this.active = active
    this.el.hidden = !active
    if (!active) return
    if (this.folder !== this.loadedFolder) void this.load()
  }

  /** Opened before Files knew its project, or switched to another one: load for the folder in view now. */
  folderChanged(): void {
    if (this.active && this.folder !== this.loadedFolder) void this.load()
  }

  setVisible(visible: boolean): void {
    if (this.filesVisible === visible) return
    this.filesVisible = visible
    if (!this.unmount) return
    if (visible) this.afterShow()
    else this.stopLive()
  }

  private openStage(tab: Tab): void {
    if (!this.unmount) {
      this.unmount = mountProfilerStage(this.stage, () => this.closeStage())
      document.addEventListener('visibilitychange', this.onVisibility)
      this.observer = new ResizeObserver(() => this.relayout())
      this.observer.observe(this.stage)
    }
    this.setTab(tab)
  }

  private closeStage(): void {
    if (!this.unmount) return
    this.unmount()
    this.unmount = null
    this.stopLive()
    document.removeEventListener('visibilitychange', this.onVisibility)
    this.observer?.disconnect()
    this.observer = null
  }

  private get folder(): string | null {
    return this.host.folder()
  }

  private get visible(): boolean {
    return this.unmount !== null && this.filesVisible && !document.hidden
  }

  private async load(): Promise<void> {
    if (this.loading) return
    this.loading = true
    const folder = this.folder
    this.loadedFolder = folder
    this.message.textContent = folder ? 'Looking for .NET tools and processes…' : 'Open a project to profile it.'
    this.renderAll()
    if (!folder) { this.loading = false; return }
    // Each part answers on its own: one failing must not leave the pane saying it is still looking.
    const failures: string[] = []
    const part = <T>(name: string, request: () => Promise<T>, fallback: T): Promise<T> =>
      request().catch((error: unknown) => { failures.push(`${name}: ${error instanceof Error ? error.message : String(error)}`); return fallback })
    const [status, processes, traces, heaps] = await Promise.all([
      part('tools', () => api.profiler.status(), this.status),
      part('processes', () => api.profiler.processes(folder), { ok: false as const, error: 'Could not list processes.' }),
      part('traces', () => api.profiler.traces(), this.traces),
      part('heap snapshots', () => api.profiler.heapList(), this.heaps)
    ])
    this.loading = false
    // The folder changed while this load ran: load again for the one in view.
    if (this.folder !== folder) { if (this.active) void this.load(); return }
    if (this.loadedFolder !== folder) return
    this.status = status
    this.processes = processes.ok ? processes.processes : []
    this.traces = traces
    this.heaps = heaps
    this.message.textContent = failures.length ? `The profiler could not load ${failures.join('; ')}` : processes.ok ? '' : processes.error
    if (!this.pid || !this.processes.some((p) => p.pid === this.pid)) this.pid = (this.processes.find((p) => p.run) ?? this.processes[0])?.pid ?? 0
    this.heap.setSnapshots(heaps)
    this.renderAll()
    this.afterShow()
  }

  private afterShow(): void {
    if (!this.visible) return
    this.relayout()
    this.tickClock()
    if (this.tab === 'counters') void this.startCounters()
    if ((this.tab === 'flame' || this.tab === 'hot') && !this.flameData && this.traces[0]) void this.openTrace(this.traces[0].id)
    if (this.tab === 'heap' && this.heaps.length > 1 && !this.heapShown) void this.compare(this.heaps[this.heaps.length - 2].id, this.heaps[this.heaps.length - 1].id)
  }

  private heapShown = false

  private relayout(): void {
    if (!this.visible) return
    if (this.tab === 'flame') this.flame.draw()
    if (this.tab === 'hot') this.hot.repaint()
    if (this.tab === 'heap') this.heap.repaint()
  }

  private visibilityChanged(): void {
    if (document.hidden) this.stopLive()
    else this.afterShow()
  }

  private stopLive(): void {
    window.clearTimeout(this.pollTimer)
    window.clearTimeout(this.clockTimer)
    if (this.counting) {
      this.counting = false
      void api.profiler.countersStop()
    }
  }

  private onTarget(): void {
    this.pid = Number(this.target.value) || 0
    void this.restartCounters()
    this.renderBar()
  }

  private async restartCounters(): Promise<void> {
    if (this.counting) {
      this.counting = false
      window.clearTimeout(this.pollTimer)
      await api.profiler.countersStop()
    }
    this.counters.clear()
    this.seq = 0
    if (this.tab === 'counters') await this.startCounters()
  }

  private async startCounters(): Promise<void> {
    if (this.counting || !this.visible) return
    if (!this.pid) { this.counters.setStatus('Pick a process to see live counters.'); return }
    if (this.paused) { this.counters.setStatus('Paused. Nothing is being collected.'); return }
    if (this.status && !this.status.tools['dotnet-counters']) { this.counters.setStatus('dotnet-counters is not installed.'); return }
    if (!this.status) return
    const pid = this.pid
    const started = await api.profiler.countersStart(pid)
    if (!started.ok) { this.counters.setStatus(started.error); return }
    if (!this.visible || pid !== this.pid) { void api.profiler.countersStop(); return }
    this.counting = true
    this.seq = 0
    this.counters.clear()
    this.counters.setStatus('Live from the running app, updated every second.')
    this.schedulePoll()
  }

  private schedulePoll(): void {
    window.clearTimeout(this.pollTimer)
    if (!this.counting || !this.visible || this.tab !== 'counters') return
    this.pollTimer = window.setTimeout(() => void this.poll(), POLL_MS)
  }

  private async poll(): Promise<void> {
    if (!this.counting || !this.visible) return
    const read = await api.profiler.countersRead(this.seq)
    if (!this.counting || !this.visible) return
    if (read.samples.length > 0) {
      this.seq = read.samples[read.samples.length - 1].seq
      this.counters.push(read.samples)
    }
    if (!read.running) {
      this.counting = false
      this.counters.setStatus(read.error ? `Counters stopped: ${read.error}` : 'The process ended.')
      return
    }
    this.schedulePoll()
  }

  private togglePause(): void {
    this.paused = !this.paused
    this.counters.setPaused(this.paused)
    if (this.paused) {
      this.stopLive()
      this.counters.setStatus('Paused. Nothing is being collected.')
    } else {
      void this.startCounters()
    }
  }

  private promptNow(): string | null {
    const name = this.processes.find((p) => p.pid === this.pid)?.name ?? 'this .NET process'
    return profilerPromptFor(this.tab, name, this.flameData, this.heapDiff)
  }

  private askAgent(): void {
    askAgentAboutProfile(this.ask, this.folder, this.promptNow())
  }

  private syncAsk(): void {
    this.ask.hidden = this.tab === 'counters'
    this.ask.disabled = this.promptNow() === null
  }

  private setTab(tab: Tab): void {
    this.tab = tab
    this.syncAsk()
    this.renderTabs()
    this.renderViews()
    if (tab !== 'counters' && this.counting) {
      this.counting = false
      window.clearTimeout(this.pollTimer)
      void api.profiler.countersStop()
    }
    this.afterShow()
  }

  private async openTrace(id: string): Promise<void> {
    if (!id) return
    this.message.textContent = 'Reading the trace…'
    const opened = await api.profiler.openTrace(id)
    if (!opened.ok) {
      this.message.textContent = opened.error
      toast(opened.error)
      return
    }
    this.message.textContent = ''
    this.openId = id
    this.flameData = opened.flame
    if (!this.traces.some((trace) => trace.id === id)) this.traces = [opened.trace, ...this.traces]
    this.flame.setData(opened.flame)
    this.hot.setData(opened.flame)
    this.syncAsk()
    this.renderTabs()
    this.renderBar()
    this.relayout()
  }

  private async openSource(frame: string): Promise<void> {
    const folder = this.folder
    const spot = folder ? await api.profiler.resolveSource({ folder, frame }) : null
    if (spot) this.host.openAt(spot.path, spot.line)
    else toast(`Could not find the source of ${frame} in this project.`, 'info')
  }

  private async record(): Promise<void> {
    const folder = this.folder
    const process = this.processes.find((p) => p.pid === this.pid)
    if (!folder || !process) return
    this.busy = 'record'
    const started = await api.profiler.recordStart({ folder, pid: process.pid, name: process.name })
    this.busy = ''
    if (!started.ok) { toast(started.error); return }
    this.status = await api.profiler.status()
    this.openStage('flame')
    this.renderBar()
    this.tickClock()
  }

  private async stopRecording(): Promise<void> {
    this.busy = 'stop'
    this.message.textContent = 'Finishing the trace…'
    this.renderBar()
    const done = await api.profiler.recordStop()
    this.busy = ''
    this.status = await api.profiler.status()
    if (!done.ok) {
      this.message.textContent = done.error
      toast(done.error)
      this.renderBar()
      return
    }
    this.message.textContent = ''
    this.traces = await api.profiler.traces()
    this.setTab('flame')
    this.openId = done.trace.id
    this.flameData = done.flame
    this.flame.setData(done.flame)
    this.hot.setData(done.flame)
    this.syncAsk()
    this.renderTabs()
    this.renderBar()
    this.relayout()
  }

  private async exportOpen(): Promise<void> {
    if (!this.openId) return
    const done = await api.profiler.exportTrace({ id: this.openId, what: this.tab === 'hot' ? 'hot' : 'trace' })
    if (done.ok) toast(`Saved ${done.path}`, 'info')
    else if (!('cancelled' in done)) toast(done.error)
  }

  private renderSide(): void {
    const traceRow = (trace: TraceInfo): HTMLElement => h('button', {
      class: `prof-item${trace.id === this.openId ? ' on' : ''}`, type: 'button', 'data-trace': trace.id,
      onClick: () => { this.openStage(this.tab === 'hot' ? 'hot' : 'flame'); void this.openTrace(trace.id) }
    }, h('b', {}, `${clock(trace.at)}${trace.durationMs !== undefined ? `, ${(trace.durationMs / 1000).toFixed(1)} s` : ''}`),
      h('small', { title: trace.label }, ...breakable(`${trace.label} \u00b7 ${(trace.bytes / 1048576).toFixed(1)} MB${trace.samples !== undefined ? ` \u00b7 ${trace.samples.toLocaleString('en-US')} samples` : ''}`)))
    const heapRow = (heap: HeapInfo, index: number): HTMLElement => h('button', {
      class: 'prof-item', type: 'button', 'data-heap': heap.id,
      onClick: () => { this.openStage('heap'); if (index > 0) void this.compare(this.heaps[index - 1].id, heap.id) }
    }, h('b', {}, `Snapshot ${index + 1}`), h('small', { title: heap.label }, ...breakable(`${heap.label} \u00b7 ${clock(heap.at)} \u00b7 ${heap.megabytes} MB`)))
    this.side.replaceChildren(
      h('div', { class: 'prof-side-title' }, 'Recent traces'),
      ...(this.traces.length ? this.traces.map(traceRow) : [h('small', { class: 'prof-muted prof-pad' }, 'None yet')]),
      h('div', { class: 'prof-side-title' }, 'Heap snapshots'),
      ...(this.heaps.length ? this.heaps.map(heapRow) : [h('small', { class: 'prof-muted prof-pad' }, 'None yet')]))
  }

  private async discard(): Promise<void> {
    const name = this.status?.recording?.name ?? 'the process'
    const ok = await confirmDialog({ title: `Discard the recording of ${name}?`, body: `The CPU samples recorded so far for ${name} are deleted and no trace is saved.`, confirmLabel: `Discard recording of ${name}` })
    if (!ok) return
    await api.profiler.recordCancel()
    this.status = await api.profiler.status()
    this.renderBar()
  }

  private async takeHeap(): Promise<void> {
    const process = this.processes.find((p) => p.pid === this.pid)
    if (!process || this.busy) return
    this.busy = 'heap'
    this.heap.setBusy(true)
    const taken = await api.profiler.heapTake({ pid: process.pid, name: process.name })
    this.busy = ''
    this.heap.setBusy(false)
    if (!taken.ok) { toast(taken.error); return }
    this.heaps = await api.profiler.heapList()
    this.heap.setSnapshots(this.heaps)
    this.renderSide()
    if (this.heaps.length > 1) await this.compare(this.heaps[this.heaps.length - 2].id, taken.snapshot.id)
    else this.heap.setDiff(null, 'Take a second snapshot to compare against this one.')
  }

  private async compare(before: string, after: string): Promise<void> {
    this.heapShown = true
    const result = await api.profiler.heapDiff({ before, after })
    if (!result.ok) { this.heapDiff = null; this.syncAsk(); this.heap.setDiff(null, result.error); return }
    this.heapDiff = result.diff
    this.heap.setSnapshots(this.heaps, { before, after })
    this.heap.setDiff(result.diff)
    this.syncAsk()
  }

  private async install(tool: ProfilerToolName): Promise<void> {
    const ok = await confirmDialog({
      title: `Install ${tool}?`,
      body: `This runs "dotnet tool install -g ${tool}" and adds ${tool} to your user profile.`,
      confirmLabel: `Install ${tool}`,
      danger: false
    })
    if (!ok) return
    this.busy = tool
    this.renderNotice()
    const result = await api.profiler.install(tool)
    this.busy = ''
    if (!result.ok) toast(`Could not install ${tool}: ${result.error}`)
    this.status = await api.profiler.status()
    this.renderAll()
    this.afterShow()
  }

  private tickClock(): void {
    window.clearTimeout(this.clockTimer)
    const recording = this.status?.recording
    if (!recording || !this.visible) return
    const text = this.stage.querySelector('#files-prof-elapsed')
    if (text) text.textContent = elapsed(Date.now() - recording.startedAt)
    this.clockTimer = window.setTimeout(() => this.tickClock(), 1000)
  }

  private renderAll(): void {
    this.renderBar()
    this.renderNotice()
    this.renderTabs()
    this.renderViews()
  }

  private renderBar(): void {
    this.target.replaceChildren(h('option', { value: '' }, this.processes.length ? 'Pick a .NET process' : 'No .NET process is running'), ...this.processes.map((p) => h('option', { value: String(p.pid) }, `${p.name} \u00b7 PID ${p.pid}${p.run ? ` \u00b7 ${p.run}` : ''}${p.port ? ` \u00b7 :${p.port}` : ''}`)))
    this.target.value = this.pid ? String(this.pid) : ''
    syncSelectMenu(this.target)
    const recording = this.status?.recording
    const canRecord = !!this.pid && !!this.status?.tools['dotnet-trace']
    const canHeap = !!this.pid && !!this.status?.tools['dotnet-gcdump']
    this.renderSide()
    const actions = recording
      ? [h('button', { class: 'btn primary small', type: 'button', id: 'files-prof-open-recording', onClick: () => this.openStage('flame') }, `Recording ${recording.name}`)]
      : [h('button', { class: 'btn primary small', type: 'button', id: 'files-prof-record', disabled: !canRecord || this.busy !== '', title: canRecord ? 'Sample the CPU of the picked process' : 'Pick a process and install dotnet-trace first', onClick: () => void this.record() }, 'Record CPU'),
          h('button', { class: 'btn small', type: 'button', id: 'files-prof-counters-open', onClick: () => this.openStage('counters') }, 'Counters'),
          h('button', { class: 'btn small', type: 'button', id: 'files-prof-heap-snap', disabled: !canHeap || this.busy !== '', title: canHeap ? 'Take a heap snapshot' : 'Pick a process and install dotnet-gcdump first', onClick: () => { this.openStage('heap'); void this.takeHeap() } }, 'Heap snapshot')]
    this.bar.replaceChildren(h('div', { class: 'prof-bar-row' }, selectMenu(this.target), h('button', { class: 'btn small', type: 'button', id: 'files-prof-refresh', onClick: () => { this.loadedFolder = null; void this.load() } }, 'Refresh')), h('div', { class: 'prof-bar-row' }, ...actions))
    this.renderStageHead()
    if (recording) this.tickClock()
  }

  private renderStageHead(): void {
    const open = this.traces.find((trace) => trace.id === this.openId)
    const recording = this.status?.recording
    this.stageTitle.textContent = recording && !open ? 'Recording' : open ? `Trace ${clock(open.at)}` : 'Profiler'
    const process = this.processes.find((p) => p.pid === this.pid)
    this.stageSub.textContent = recording
      ? `${recording.name}. Sampling the CPU. Use the app as normal, then stop.`
      : open ? `${open.durationMs !== undefined ? `${(open.durationMs / 1000).toFixed(1)} s of ` : ''}${open.label}${open.samples !== undefined ? `, ${open.samples.toLocaleString('en-US')} samples` : ''}.`
        : process ? `${process.name}, PID ${process.pid}.` : 'Pick a .NET process in the left column.'
    this.recCard.hidden = !recording
    if (recording) {
      this.recCard.replaceChildren(
        h('div', { class: 'prof-kpis' }, h('div', { class: 'prof-kpi' }, h('small', {}, 'Elapsed'), h('strong', { id: 'files-prof-elapsed' }, elapsed(Date.now() - recording.startedAt)))),
        h('div', { class: 'prof-bar-row' }, h('span', { class: 'prof-rec', id: 'files-prof-recording' }, `Recording ${recording.name}`),
          h('button', { class: 'btn primary small', type: 'button', id: 'files-prof-stop', disabled: this.busy === 'stop', onClick: () => void this.stopRecording() }, 'Stop and open trace'),
          h('button', { class: 'btn small', type: 'button', id: 'files-prof-discard', onClick: () => void this.discard() }, 'Discard')))
    }
    this.tabs.hidden = !!recording
    this.body.hidden = !!recording
  }

  private renderNotice(): void {
    const status = this.status
    if (!status) { this.notice.replaceChildren(); return }
    if (!status.dotnet) {
      this.notice.replaceChildren(h('span', {}, 'The .NET SDK was not found, so there is nothing to profile. Install the SDK from dotnet.microsoft.com and press Refresh.'))
      return
    }
    const missing = PROFILER_TOOLS.filter((tool) => !status.tools[tool])
    this.notice.replaceChildren(...missing.map((tool) => h('div', { class: 'prof-install', 'data-tool': tool },
      h('span', {}, `${tool} is not installed. ${tool === 'dotnet-trace' ? 'It records CPU traces.' : tool === 'dotnet-counters' ? 'It feeds the live counters.' : 'It takes heap snapshots.'}`),
      h('button', { class: 'btn small', type: 'button', disabled: this.busy === tool, 'data-install': tool, onClick: () => void this.install(tool) }, this.busy === tool ? 'Installing…' : `Install ${tool}`))))
  }

  private renderTabs(): void {
    this.tabs.replaceChildren(...TABS.map((tab) => h('button', {
      class: `prof-tab${this.tab === tab.id ? ' on' : ''}`, type: 'button', role: 'tab', id: `files-prof-tab-${tab.id}`, 'aria-selected': String(this.tab === tab.id), onClick: () => this.setTab(tab.id)
    }, tab.label)), h('span', { class: 'prof-grow' }), ...(this.openId && (this.tab === 'flame' || this.tab === 'hot') ? [h('button', { class: 'btn small', type: 'button', id: 'files-prof-export', onClick: () => void this.exportOpen() }, this.tab === 'hot' ? 'Export hot spots' : 'Export trace')] : []))
  }

  private renderViews(): void {
    this.counters.el.hidden = this.tab !== 'counters'
    this.flame.el.hidden = this.tab !== 'flame'
    this.hot.el.hidden = this.tab !== 'hot'
    this.heap.el.hidden = this.tab !== 'heap'
    if ((this.tab === 'flame' || this.tab === 'hot') && this.traces.length === 0) this.message.textContent = this.message.textContent || 'No trace yet. Pick a process and press Record CPU.'
    else if (this.message.textContent === 'No trace yet. Pick a process and press Record CPU.') this.message.textContent = ''
  }
}

import { api } from '../../api'
import { openContextMenu } from '../../components/contextMenu'
import { confirmDialog } from '../../components/dialogs'
import { toast } from '../../components/toast'
import { h, icon } from '../../dom'
import { ICONS } from '../../icons'
import type { HistoryVersion } from '../../../shared/localHistoryIpc'
import { dayGroup, foldedDiff, hasChanges, whenLabel } from '../../../shared/historyDiff'
import { onEditorChange } from '../editorHooks'
import type { SideView, SideViewHost } from '../sideViewRegistry'
import { mountOverTheStage } from './stageOverlay'
import './history.css'

const SOURCE_ICON = { you: ICONS.file, agent: ICONS.toolAgent, git: ICONS.commit, buffer: ICONS.file, disk: ICONS.file } as const
const SOURCE_TITLE = { you: 'Saved', agent: 'Agent edit', git: 'Commit', buffer: 'Unsaved buffer kept', disk: 'Disk version kept' } as const
const baseName = (path: string): string => path.split('/').pop() ?? path
const MAX_DIFF_ROWS = 400
const NOW = 'now'

type SourceFilter = 'all' | 'you' | 'agent' | 'git'
const FILTERS: ReadonlyArray<{ id: SourceFilter; label: string }> = [
  { id: 'all', label: 'All sources' },
  { id: 'you', label: 'Saves (you)' },
  { id: 'agent', label: 'Agents' },
  { id: 'git', label: 'Git' }
]
const matches = (filter: SourceFilter, version: HistoryVersion): boolean =>
  filter === 'all' || (filter === 'you' ? version.source === 'you' || version.source === 'buffer' || version.source === 'disk' : version.source === filter)

/**
 * The History tab of the left column lists the versions kept of the open file (with a "Now" row and a source filter).
 * Picking one shows its diff in the editor area, over the editor, with Compare with and a confirmed Restore.
 */
export class TimelineView implements SideView {
  readonly id = 'history'
  readonly label = 'History'
  readonly el = h('div', { class: 'files-history', id: 'files-history', hidden: true })
  private readonly fileName = h('span', { class: 'files-history-file', id: 'files-history-file' })
  private readonly filterButton = h('button', { class: 'tsel files-history-filter', type: 'button', id: 'files-history-filter', 'aria-haspopup': 'menu', onClick: () => this.openFilter() })
  private readonly list = h('div', { class: 'files-history-list', id: 'files-history-list', role: 'listbox', 'aria-label': 'Versions' })
  private filter: SourceFilter = 'all'
  private closeView: (() => void) | null = null
  private active = false
  private path: string | null = null
  private versions: HistoryVersion[] = []
  private selected: string | null = null
  private token = 0
  private watchTimer = 0
  private readonly stop: () => void

  constructor(private readonly host: SideViewHost) {
    this.el.append(
      h('div', { class: 'files-history-head' }, h('b', {}, 'Timeline'), this.fileName, h('button', { class: 'icon-btn', type: 'button', id: 'files-history-refresh', title: 'Refresh', 'aria-label': 'Refresh timeline', onClick: () => void this.reload() }, icon(ICONS.refresh))),
      this.filterButton,
      this.list
    )
    this.stop = onEditorChange(() => this.onEditorChange())
    this.renderFilter()
    this.renderEmpty('Open a file to see its history.')
  }

  activate(active: boolean): void {
    this.active = active
    if (active) void this.reload()
    else this.closeDetail()
  }

  destroy(): void {
    this.stop()
    window.clearTimeout(this.watchTimer)
    this.closeDetail()
  }

  private filterLabel(): string {
    return FILTERS.find((entry) => entry.id === this.filter)?.label ?? ''
  }

  private renderFilter(): void {
    const name = this.path ? baseName(this.path) : 'No file'
    this.filterButton.replaceChildren(h('span', {}, `${name} · ${this.filterLabel().toLowerCase()}`), icon(ICONS.chevronDown))
    this.fileName.textContent = this.path ? baseName(this.path) : ''
    this.filterButton.title = this.path ?? ''
  }

  private openFilter(): void {
    const rect = this.filterButton.getBoundingClientRect()
    openContextMenu({
      x: rect.left,
      y: rect.bottom,
      anchor: rect,
      label: 'Sources',
      returnFocus: this.filterButton,
      entries: FILTERS.map((entry) => ({ label: entry.label, current: entry.id === this.filter, run: () => { this.filter = entry.id; this.selected = null; this.closeDetail(); void this.reload() } }))
    })
  }

  private closeDetail(): void {
    this.closeView?.()
    this.closeView = null
  }

  private deselect(): void {
    this.selected = null
    this.closeDetail()
    this.renderList()
  }

  private onEditorChange(): void {
    if (!this.active) return
    window.clearTimeout(this.watchTimer)
    this.watchTimer = window.setTimeout(() => {
      if (this.host.activePath() !== this.path) void this.reload()
    }, 300)
  }

  private async reload(): Promise<void> {
    const folder = this.host.folder()
    const path = this.host.activePath()
    const token = ++this.token
    if (path !== this.path) {
      this.closeDetail()
      this.selected = null
    }
    this.path = path
    this.renderFilter()
    if (!folder || !path) {
      this.versions = []
      this.renderEmpty('Open a file to see its history.')
      return
    }
    const result = await api.localHistory.list({ folder, path, git: this.filter === 'all' || this.filter === 'git' }).catch((error: Error) => ({ ok: false as const, error: error.message }))
    if (token !== this.token) return
    if (!result.ok) {
      this.versions = []
      this.renderEmpty(result.error)
      return
    }
    this.versions = result.versions.filter((version) => matches(this.filter, version))
    if (this.selected !== NOW && !this.versions.some((version) => version.id === this.selected)) this.selected = null
    this.renderList()
    if (this.selected) void this.showVersion(this.selected)
    else this.closeDetail()
  }

  private renderEmpty(text: string): void {
    this.list.replaceChildren(h('div', { class: 'files-history-empty', id: 'files-history-empty' }, text))
  }

  private renderList(): void {
    const now = Date.now()
    const rows: HTMLElement[] = []
    if (this.path) {
      rows.push(h('button', { class: `files-history-item${this.selected === NOW ? ' on' : ''}`, type: 'button', role: 'option', id: 'files-history-now', 'aria-selected': String(this.selected === NOW), 'data-source': 'now', onClick: () => void this.showVersion(NOW) },
        icon(ICONS.file), h('span', { class: 'files-history-text' }, h('b', {}, 'Now'), h('small', {}, 'Unsaved buffer'))))
      if (this.versions.length === 0) rows.push(h('div', { class: 'files-history-empty', id: 'files-history-empty' }, 'No versions yet. Saves and agent edits are kept here.'))
    }
    let group = ''
    for (const version of this.versions) {
      const name = dayGroup(version.at, now)
      if (name !== group) {
        group = name
        rows.push(h('div', { class: 'files-history-group' }, name))
      }
      const by = version.by ? ` · ${version.by}` : ''
      rows.push(h('button', {
        class: `files-history-item${version.id === this.selected ? ' on' : ''}`,
        type: 'button',
        role: 'option',
        'aria-selected': String(version.id === this.selected),
        'data-version': version.id,
        'data-source': version.source,
        onClick: () => void this.showVersion(version.id)
      }, icon(SOURCE_ICON[version.source]), h('span', { class: 'files-history-text' }, h('b', {}, version.label ?? SOURCE_TITLE[version.source]), h('small', {}, `${whenLabel(version.at, now)}${by}`))))
    }
    this.list.replaceChildren(...rows)
  }

  private async readText(folder: string, path: string, id: string): Promise<string | null> {
    if (id === NOW) return this.host.editor()?.getText() ?? ''
    const read = await api.localHistory.read({ folder, path, id }).catch(() => null)
    return read?.ok ? read.text : null
  }

  private async showVersion(id: string, against: string = NOW): Promise<void> {
    const folder = this.host.folder()
    const path = this.host.activePath()
    const version = this.versions.find((entry) => entry.id === id)
    if (!folder || !path || (id !== NOW && !version)) return
    this.selected = id
    this.renderList()
    const token = ++this.token
    const name = baseName(path)
    const now = Date.now()
    const when = version ? whenLabel(version.at, now) : 'Now'
    const target = this.versions.find((entry) => entry.id === against)
    const body = h('div', { class: 'files-history-diff', id: 'files-history-diff', role: 'table', 'aria-label': 'Changes since this version' })
    const tools = h('div', { class: 'files-history-tools' },
      id === NOW ? null : h('button', { class: 'btn small', type: 'button', id: 'files-history-compare', 'aria-haspopup': 'menu', onClick: (event: Event) => this.openCompare(id, (event.currentTarget as HTMLElement).getBoundingClientRect()) }, icon(ICONS.compare), `Compare with ${target ? whenLabel(target.at, now) : 'now'}`, icon(ICONS.chevronDown)),
      id === NOW || !version ? null : h('button', { class: 'btn primary small', type: 'button', id: 'files-history-restore', onClick: () => void this.restore(version) }, 'Restore this version'),
      h('button', { class: 'icon-btn', type: 'button', id: 'files-history-close', title: 'Close', 'aria-label': 'Close the history view', onClick: () => this.deselect() }, icon(ICONS.close)))
    const crumb = h('div', { class: 'files-history-crumb' }, h('span', {}, `Timeline · ${name} · ${when}${version?.label ? ` · ${version.label}` : ''}`), tools)
    const view = h('section', { class: 'files-history-view', id: 'files-history-view', role: 'region', 'aria-label': `History of ${name}` }, crumb, body)
    this.closeDetail()
    this.closeView = mountOverTheStage(view, () => this.deselect())
    if (id === NOW) {
      body.append(h('div', { class: 'files-history-empty big' }, icon(ICONS.file), h('div', {}, 'Pick an earlier entry to see what changed since then.')))
      return
    }
    const [before, after] = await Promise.all([this.readText(folder, path, id), this.readText(folder, path, against)])
    if (token !== this.token) return
    if (before === null || after === null) {
      body.append(h('div', { class: 'files-history-empty' }, 'That version is no longer kept.'))
      return
    }
    const rows = foldedDiff(before, after)
    if (!hasChanges(rows)) body.append(h('div', { class: 'files-history-empty' }, against === NOW ? 'Same as the text now.' : 'The two versions are the same.'))
    for (const row of rows.slice(0, MAX_DIFF_ROWS)) {
      if (row.kind === 'fold') body.append(h('div', { class: 'files-history-fold' }, `${row.count} unchanged line${row.count === 1 ? '' : 's'}`))
      else body.append(h('div', { class: `files-history-line ${row.kind}` }, h('span', { class: 'files-history-mark' }, row.kind === 'add' ? '+' : row.kind === 'del' ? '−' : ''), h('span', { class: 'files-history-code' }, row.text || ' ')))
    }
    if (rows.length > MAX_DIFF_ROWS) body.append(h('div', { class: 'files-history-fold' }, `${rows.length - MAX_DIFF_ROWS} more rows not shown`))
  }

  private openCompare(id: string, rect: DOMRect): void {
    const now = Date.now()
    const others = this.versions.filter((entry) => entry.id !== id).slice(0, 12)
    openContextMenu({
      x: rect.left,
      y: rect.bottom,
      anchor: rect,
      label: 'Compare with',
      entries: [
        { label: 'Now', run: () => void this.showVersion(id, NOW) },
        ...others.map((entry) => ({ label: `${whenLabel(entry.at, now)} · ${entry.label ?? SOURCE_TITLE[entry.source]}`, run: () => void this.showVersion(id, entry.id) }))
      ]
    })
  }

  private async restore(version: HistoryVersion): Promise<void> {
    const doc = this.host.activeDoc()
    const folder = this.host.folder()
    const path = this.host.activePath()
    if (!doc || !doc.editor || !folder || !path) return
    const name = baseName(path)
    const text = await this.readText(folder, path, version.id)
    if (text === null) {
      toast(`That version of ${name} is no longer kept.`)
      return
    }
    const when = whenLabel(version.at, Date.now())
    const what = version.label ? `${when}, ${version.label}` : when
    const ok = await confirmDialog({
      title: `Restore ${name}?`,
      body: `Replace ${name} with the version from ${what}? The text it has now stays in the timeline.`,
      confirmLabel: `Restore ${name} to ${when}`,
      danger: true
    })
    if (!ok) return
    await api.localHistory.snapshot({ folder, path, text: doc.editor.getText(), source: 'buffer' }).catch(() => undefined)
    doc.editor.setText(text)
    const outcome = await doc.overwrite()
    if (outcome === 'failed') {
      toast(`Could not restore ${name}.`)
      return
    }
    this.host.say(`Restored ${name} to ${when}`)
    this.selected = null
    this.closeDetail()
    await this.reload()
  }
}

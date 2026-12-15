import { api } from '../../api'
import { confirmDialog } from '../../components/dialogs'
import { toast } from '../../components/toast'
import { h, icon } from '../../dom'
import { ICONS } from '../../icons'
import type { HistoryVersion } from '../../../shared/localHistoryIpc'
import { dayGroup, foldedDiff, hasChanges, whenLabel } from '../../../shared/historyDiff'
import { onEditorChange } from '../editorHooks'
import type { SideView, SideViewHost } from '../sideViewRegistry'
import './history.css'

const SOURCE_ICON = { you: ICONS.file, agent: ICONS.toolAgent, git: ICONS.commit, buffer: ICONS.file, disk: ICONS.file } as const
const SOURCE_TITLE = { you: 'Saved', agent: 'Agent edit', git: 'Commit', buffer: 'Unsaved buffer kept', disk: 'Disk version kept' } as const
const baseName = (path: string): string => path.split('/').pop() ?? path
const MAX_DIFF_ROWS = 400

/** The History tab of the left column: the versions kept of the open file, a diff of one against the text now, and a confirmed restore. */
export class TimelineView implements SideView {
  readonly id = 'history'
  readonly label = 'History'
  readonly el = h('div', { class: 'files-history', id: 'files-history', hidden: true })
  private readonly fileName = h('div', { class: 'files-history-file', id: 'files-history-file' })
  private readonly gitToggle = h('input', { type: 'checkbox', id: 'files-history-git', checked: true, onChange: () => void this.reload() }) as HTMLInputElement
  private readonly list = h('div', { class: 'files-history-list', id: 'files-history-list', role: 'listbox', 'aria-label': 'Versions' })
  private readonly detail = h('div', { class: 'files-history-detail', id: 'files-history-detail' })
  private active = false
  private path: string | null = null
  private versions: HistoryVersion[] = []
  private selected: string | null = null
  private token = 0
  private watchTimer = 0
  private readonly stop: () => void

  constructor(private readonly host: SideViewHost) {
    this.el.append(
      h('div', { class: 'files-history-head' }, h('b', {}, 'Timeline'), h('button', { class: 'icon-btn', type: 'button', id: 'files-history-refresh', title: 'Refresh', 'aria-label': 'Refresh timeline', onClick: () => void this.reload() }, icon(ICONS.refresh))),
      this.fileName,
      h('label', { class: 'files-history-opt' }, this.gitToggle, 'Include git commits'),
      this.list,
      this.detail
    )
    this.stop = onEditorChange(() => this.onEditorChange())
    this.renderEmpty('Open a file to see its history.')
  }

  activate(active: boolean): void {
    this.active = active
    if (active) void this.reload()
  }

  destroy(): void {
    this.stop()
    window.clearTimeout(this.watchTimer)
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
    this.path = path
    if (!folder || !path) {
      this.versions = []
      this.fileName.textContent = ''
      this.renderEmpty('Open a file to see its history.')
      return
    }
    this.fileName.textContent = baseName(path)
    this.fileName.title = path
    const result = await api.localHistory.list({ folder, path, git: this.gitToggle.checked }).catch((error: Error) => ({ ok: false as const, error: error.message }))
    if (token !== this.token) return
    if (!result.ok) {
      this.versions = []
      this.renderEmpty(result.error)
      return
    }
    this.versions = result.versions
    if (!this.versions.some((version) => version.id === this.selected)) this.selected = null
    this.renderList()
    if (this.selected) void this.showVersion(this.selected)
    else this.renderEmpty(this.versions.length === 0 ? 'No versions yet. Saves and agent edits are kept here.' : 'Pick an entry to see what changed since then.')
  }

  private renderEmpty(text: string): void {
    if (this.versions.length > 0) this.renderList()
    else this.list.replaceChildren()
    this.detail.replaceChildren(h('div', { class: 'files-history-empty', id: 'files-history-empty' }, text))
  }

  private renderList(): void {
    const now = Date.now()
    const rows: HTMLElement[] = []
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

  private async showVersion(id: string): Promise<void> {
    const folder = this.host.folder()
    const path = this.host.activePath()
    const version = this.versions.find((entry) => entry.id === id)
    if (!folder || !path || !version) return
    this.selected = id
    this.renderList()
    const token = ++this.token
    const read = await api.localHistory.read({ folder, path, id }).catch((error: Error) => ({ ok: false as const, error: error.message }))
    if (token !== this.token) return
    if (!read.ok) {
      this.detail.replaceChildren(h('div', { class: 'files-history-empty' }, read.error))
      return
    }
    const current = this.host.editor()?.getText() ?? ''
    const rows = foldedDiff(read.text, current)
    const body = h('div', { class: 'files-history-diff', id: 'files-history-diff', role: 'table', 'aria-label': 'Changes since this version' })
    if (!hasChanges(rows)) body.append(h('div', { class: 'files-history-empty' }, 'Same as the text now.'))
    for (const row of rows.slice(0, MAX_DIFF_ROWS)) {
      if (row.kind === 'fold') body.append(h('div', { class: 'files-history-fold' }, `${row.count} unchanged line${row.count === 1 ? '' : 's'}`))
      else body.append(h('div', { class: `files-history-line ${row.kind}` }, h('span', { class: 'files-history-mark' }, row.kind === 'add' ? '+' : row.kind === 'del' ? '−' : ''), h('span', { class: 'files-history-code' }, row.text || ' ')))
    }
    if (rows.length > MAX_DIFF_ROWS) body.append(h('div', { class: 'files-history-fold' }, `${rows.length - MAX_DIFF_ROWS} more rows not shown`))
    const when = whenLabel(version.at, Date.now())
    this.detail.replaceChildren(
      h('div', { class: 'files-history-actions' }, h('span', { class: 'files-history-title' }, `Changes since ${when}`), h('button', { class: 'btn primary small', type: 'button', id: 'files-history-restore', onClick: () => void this.restore(version, read.text) }, 'Restore this version')),
      body
    )
  }

  private async restore(version: HistoryVersion, text: string): Promise<void> {
    const doc = this.host.activeDoc()
    const folder = this.host.folder()
    const path = this.host.activePath()
    if (!doc || !doc.editor || !folder || !path) return
    const name = baseName(path)
    const when = whenLabel(version.at, Date.now())
    const what = version.label ? `${when}, ${version.label}` : when
    const ok = await confirmDialog({
      title: `Restore ${name}?`,
      body: `Replace ${name} with the version from ${what}? The text it has now stays in the timeline.`,
      confirmLabel: `Restore ${name} to ${when}`,
      danger: true
    })
    if (!ok) return
    const now = doc.editor.getText()
    await api.localHistory.snapshot({ folder, path, text: now, source: 'buffer' }).catch(() => undefined)
    doc.editor.setText(text)
    const outcome = await doc.overwrite()
    if (outcome === 'failed') {
      toast(`Could not restore ${name}.`)
      return
    }
    this.host.say(`Restored ${name} to ${when}`)
    this.selected = null
    await this.reload()
  }
}

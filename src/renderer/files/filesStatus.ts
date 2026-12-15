import { checkoutLabel } from '../../shared/filesWorkspace'
import { runningSummary, runningText } from '../../shared/runStatus'
import { languageLabel } from './languageInfo'
import { h } from '../dom'
import { encodingLabel, TEXT_ENCODINGS } from '../../shared/textEncodings'
import { openContextMenu } from '../components/contextMenu'
import { lspLanguageFor } from '../../shared/lsp'
import { LANGUAGE_NAME, serverLabel } from './lsp/lspNotice'
import { lspStore } from './lsp/lspStore'
import type { FileDoc } from './fileDoc'
import type { FilesCheckout } from '../../shared/filesWorkspace'
import type { FilesContext } from './filesContext'
import type { FilesModel } from './filesModel'

const FLASH_MS = 1600

export class FilesStatus {
  readonly el = h('div', { class: 'files-status', id: 'files-status' })
  readonly worktreeNote = h('div', { class: 'files-worktree', id: 'files-live-note', role: 'status', hidden: true }, 'Live updates are off for this folder')
  private flashTimer: number | undefined

  constructor(private readonly ctx: FilesContext) {}

  private get m(): FilesModel {
    return this.ctx.m
  }

  setFlash(text: string): void {
    this.m.flash = text
    this.renderStatus()
    window.clearTimeout(this.flashTimer)
    this.flashTimer = window.setTimeout(() => {
      this.m.flash = ''
      this.renderStatus()
    }, FLASH_MS)
  }

  renderLiveNote(): void {
    this.worktreeNote.hidden = !this.m.watchFailed
  }

  private encodingButton(doc: FileDoc): HTMLElement {
    return h('button', {
      class: 'files-status-pos', type: 'button', id: 'files-status-encoding', title: 'Choose the encoding', 'aria-haspopup': 'menu',
      onClick: (event: Event) => this.openEncodingMenu(doc, event.currentTarget as HTMLElement)
    }, encodingLabel(doc.encoding))
  }

  private openEncodingMenu(doc: FileDoc, anchor: HTMLElement): void {
    const box = anchor.getBoundingClientRect()
    const reopen = (id: string): void => void doc.reopenWithEncoding(id).then((ok) => {
      this.setFlash(ok ? `Reopened ${doc.path} as ${encodingLabel(id)}` : `${encodingLabel(id)} can't read this file.`)
      this.ctx.shell.renderAll()
    })
    openContextMenu({
      x: box.left, y: box.top, anchor: box, label: 'Encoding', returnFocus: anchor,
      entries: [
        { heading: 'Reopen with encoding' },
        ...TEXT_ENCODINGS.map((entry) => ({ label: entry.label, current: entry.id === doc.encoding, disabled: doc.dirty, run: () => reopen(entry.id) })),
        'separator',
        { heading: 'Save with encoding' },
        ...TEXT_ENCODINGS.map((entry) => ({ label: entry.label, current: entry.id === doc.encoding, disabled: doc.truncated || doc.readOnlyFile, run: () => { doc.saveWithEncoding(entry.id); this.renderStatus() } }))
      ]
    })
  }

  /** The caret moved: only the line and column change, so only that button's text is written. */
  updateCursor(): void {
    const doc = this.m.active()
    const cursor = doc?.editor && doc.status === 'ready' ? doc.editor.cursor() : null
    const button = this.el.querySelector('#files-status-pos')
    if (!cursor || !button) return this.renderStatus()
    const text = `Ln ${cursor.line}, Col ${cursor.col}`
    if (button.textContent !== text) button.textContent = text
  }

  renderStatus(): void {
    const doc = this.m.active()
    const checkout = this.m.currentCheckout()
    const running = runningSummary(this.ctx.runPanel.runList, this.m.target?.folder ?? null)
    const runEl = running ? h('span', { class: 'files-status-run', id: 'files-status-run', title: 'A run command is running in this checkout' }, runningText(running)) : null
    this.el.hidden = !doc && !checkout && !running
    if (!doc) {
      this.el.replaceChildren(...(runEl ? [runEl] : []), h('span', { class: 'spacer' }), ...(checkout ? [h('span', { title: checkout.folder }, checkoutLabel(checkout))] : []))
      return
    }
    const cursor = doc.editor && doc.status === 'ready' ? doc.editor.cursor() : null
    const position = cursor
      ? h('button', { class: 'files-status-pos', id: 'files-status-pos', type: 'button', title: 'Go to line (Ctrl+G)', onClick: () => this.ctx.nav.openLinePicker() }, `Ln ${cursor.line}, Col ${cursor.col}`)
      : null
    const left = h('span', {}, ...(position ? [position, '  ·  '] : []), languageLabel(doc.path))
    const engine = this.ctx.nav.engineLine()
    const language = lspLanguageFor(doc.path)
    const serverState = language && this.m.target ? lspStore.stateOf(this.m.target.folder, language) : undefined
    const serverText = serverLabel(serverState)
    const serverEl = language && serverText
      ? h('span', { class: `files-status-server${serverState?.state === 'ready' ? ' good' : ''}`, id: 'files-status-server', title: `${LANGUAGE_NAME[language]} language server` }, serverText)
      : null
    const engineEl = !serverEl && engine.text
      ? h('span', { class: 'files-status-engine', id: 'files-status-engine' }, engine.text, ...(engine.action ? [' ', h('button', { class: 'files-status-link', type: 'button', onClick: () => void this.ctx.nav.runEngineAction() }, engine.actionLabel)] : []))
      : null
    let mode = doc.truncated ? 'Read only · showing the start of a large file' : doc.readOnlyFile ? 'Read only · this file cannot be written' : ''
    if (doc.deleted) mode = 'Deleted since main'
    else if (doc.changes) mode = 'Showing changes since main'
    else if (this.ctx.stage.previewing(doc)) mode = 'Preview'
    else if (doc.status !== 'ready') mode = ''
    else if (doc.dirty && !doc.readOnlyFile) mode = 'Unsaved · Ctrl+S to save'
    const stat = doc.stat
    const statEl = stat
      ? h('span', { class: 'files-stat' }, h('span', { class: 'plus' }, `+${stat.added}`), ' ', h('span', { class: 'minus' }, `−${stat.removed}`), doc.newFile ? ' new file' : ' since main')
      : null
    this.el.replaceChildren(left, h('span', { class: 'files-status-mode' }, this.m.flash || mode), h('span', { class: 'spacer' }), ...(engineEl ? [engineEl] : []), ...(doc.status === 'ready' && !doc.changes ? [this.encodingButton(doc)] : []), ...(runEl ? [runEl] : []), ...(checkout ? [h('span', { title: checkout.folder }, checkoutLabel(checkout))] : []), ...(statEl ? [statEl] : []), ...(serverEl ? [serverEl] : []), ...(this.m.watchFailed ? [this.worktreeNote] : []))
  }
}

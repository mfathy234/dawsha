import { api } from '../api'
import { h, icon, iconButton, leave } from '../dom'
import { ICONS } from '../icons'
import { clipName } from '../../shared/clipboardHistory'
import type { ClipItem, ClipPage } from '../../shared/appTools'
import { formatAgo } from '../../shared/updates'
import { pasteIntoFocusedSession } from '../clipboardPaste'
import { confirmDialog } from './dialogs'
import { popupDismissButton } from './popupDismiss'
import { toast } from './toast'
import './clipboardPanel.css'

const POPOVER_WIDTH = 400
const PAGE_SIZE = 25
const SEARCH_DELAY_MS = 150
export const CLIPBOARD_SVG =
  '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><rect x="8" y="2" width="8" height="4" rx="1"/><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/></svg>'

let active: ClipboardButton | null = null

/** Opens or closes the clipboard history from outside the top bar, such as the command palette. */
export function toggleClipboardHistory(): void {
  active?.toggle()
}

export class ClipboardButton {
  readonly el: HTMLButtonElement
  private popover: HTMLElement | null = null
  private pinnedOnly = false
  private query = ''
  private limit = PAGE_SIZE
  private page: ClipPage | null = null
  private confirming = false
  private searchTimer: ReturnType<typeof setTimeout> | undefined
  private refreshTimer: ReturnType<typeof setTimeout> | undefined
  private stopWatching: (() => void) | null = null
  private ticket = 0
  private readonly list = h('div', { class: 'clip-list', id: 'clipboard-list' })
  private readonly head = h('div', { class: 'clip-toolbar' })
  private readonly search = h('input', { class: 'text-input clip-search', type: 'search', id: 'clipboard-search', placeholder: 'Search history', 'aria-label': 'Search history', autocomplete: 'off' })

  constructor() {
    this.el = h('button', { class: 'btn ghost topbar-tool clipboard-button', type: 'button', id: 'clipboard-button', 'aria-haspopup': 'dialog', 'aria-expanded': 'false', 'aria-label': 'Clipboard history', title: 'Clipboard history', onClick: () => this.toggle() },
      h('span', { class: 'tool-icon', 'aria-hidden': 'true' }, icon(CLIPBOARD_SVG)))
    this.search.addEventListener('input', () => {
      clearTimeout(this.searchTimer)
      this.searchTimer = setTimeout(() => {
        this.query = this.search.value
        this.limit = PAGE_SIZE
        void this.load()
      }, SEARCH_DELAY_MS)
    })
    active = this
  }

  toggle(): void {
    if (this.popover) this.close(true)
    else this.open()
  }

  private open(): void {
    this.popover = h('div', { class: 'popover clipboard-popover', role: 'dialog', 'aria-labelledby': 'clipboard-title', tabindex: '-1', style: this.placement() },
      h('div', { class: 'popup-head clipboard-head' }, h('h2', { class: 'popover-title', id: 'clipboard-title' }, 'Clipboard history'), popupDismissButton(() => this.close(true))),
      this.head, h('div', { class: 'clip-search-row' }, this.search), this.list)
    document.body.appendChild(this.popover)
    this.el.setAttribute('aria-expanded', 'true')
    document.addEventListener('pointerdown', this.outside, true)
    document.addEventListener('keydown', this.onKey, true)
    this.stopWatching = api.appTools.clips.onChanged(() => this.scheduleRefresh())
    this.query = ''
    this.search.value = ''
    this.pinnedOnly = false
    this.limit = PAGE_SIZE
    void this.load()
    this.search.focus()
  }

  private placement(): string {
    const rect = this.el.getBoundingClientRect()
    if (rect.width === 0) return `left:${Math.round(window.innerWidth / 2 - POPOVER_WIDTH / 2)}px;top:64px;width:${POPOVER_WIDTH}px`
    const right = Math.max(8, Math.round(window.innerWidth - rect.right))
    return `right:${right}px;top:${Math.round(rect.bottom + 6)}px;width:${POPOVER_WIDTH}px`
  }

  private close(returnFocus: boolean): void {
    if (!this.popover) return
    document.removeEventListener('pointerdown', this.outside, true)
    document.removeEventListener('keydown', this.onKey, true)
    this.stopWatching?.()
    this.stopWatching = null
    clearTimeout(this.searchTimer)
    clearTimeout(this.refreshTimer)
    leave(this.popover)
    this.popover = null
    this.page = null
    this.list.replaceChildren()
    this.el.setAttribute('aria-expanded', 'false')
    if (returnFocus) this.el.focus()
  }

  private readonly outside = (event: Event): void => {
    const target = event.target as Node
    if (this.popover && !this.confirming && !this.popover.contains(target) && !this.el.contains(target) && !(target as HTMLElement).closest?.('.overlay')) this.close(false)
  }

  private readonly onKey = (event: KeyboardEvent): void => {
    if (event.key !== 'Escape' || this.confirming || document.querySelector('.overlay:not(.leaving)')) return
    event.preventDefault()
    event.stopPropagation()
    this.close(true)
  }

  private scheduleRefresh(): void {
    clearTimeout(this.refreshTimer)
    this.refreshTimer = setTimeout(() => void this.load(), SEARCH_DELAY_MS)
  }

  private async load(): Promise<void> {
    const ticket = (this.ticket += 1)
    const page = await api.appTools.clips.page({ query: this.query, pinnedOnly: this.pinnedOnly, offset: 0, limit: this.limit })
    if (ticket !== this.ticket || !this.popover) return
    this.page = page
    this.renderToolbar(page)
    this.renderList(page)
  }

  private renderToolbar(page: ClipPage): void {
    const tab = (label: string, pinned: boolean, id: string): HTMLElement =>
      h('button', { class: 'tab', type: 'button', id, 'aria-pressed': String(this.pinnedOnly === pinned), onClick: () => { this.pinnedOnly = pinned; this.limit = PAGE_SIZE; void this.load() } }, label)
    const unpinned = page.all - page.pinned
    this.head.replaceChildren(
      h('div', { class: 'segmented', role: 'group', 'aria-label': 'Show' }, tab('Recent', false, 'clipboard-recent'), tab('Pinned', true, 'clipboard-pinned')),
      h('button', { class: 'btn ghost small', type: 'button', id: 'clipboard-clear', disabled: unpinned === 0, onClick: () => void this.confirmClear(unpinned) }, 'Clear unpinned'))
  }

  private renderList(page: ClipPage): void {
    const rows = page.items.map((item) => this.row(item))
    const empty = page.items.length === 0 ? [h('div', { class: 'clip-empty', role: 'status' }, this.query !== '' ? 'No matching clips' : this.pinnedOnly ? 'Nothing is pinned.' : 'Text you copy in Dawsha appears here.')] : []
    const more = page.total > page.items.length ? [h('button', { class: 'btn ghost small clip-more', type: 'button', id: 'clipboard-more', onClick: () => { this.limit += PAGE_SIZE; void this.load() } }, `Show more (${page.total - page.items.length})`)] : []
    const note = page.persisted ? [] : [h('p', { class: 'hint clip-note' }, 'This computer cannot encrypt files, so the history is not kept after you quit.')]
    this.list.replaceChildren(...note, ...empty, ...rows, ...more)
  }

  private row(item: ClipItem): HTMLElement {
    const name = clipName(item.preview)
    return h('div', { class: 'clip-row', 'data-clip-id': item.id },
      h('div', { class: 'clip-meta' },
        h('span', { class: 'clip-kind' }, item.kind),
        h('time', { class: 'clip-time' }, formatAgo(item.at, Date.now())),
        h('span', { class: 'clip-spacer' }),
        iconButton(item.pinned ? `Unpin ${name}` : `Pin ${name}`, ICONS.pin, () => void api.appTools.clips.togglePin(item.id), `small clip-pin${item.pinned ? ' on' : ''}`),
        iconButton(`Copy ${name}`, ICONS.copy, () => void this.copy(item), 'small clip-copy'),
        iconButton(`Delete ${name}`, ICONS.close, () => void this.confirmDelete(item), 'small clip-delete')),
      h('pre', { class: 'clip-text', dir: 'auto' }, item.preview),
      h('div', { class: 'clip-actions' },
        h('button', { class: 'btn small clip-paste', type: 'button', onClick: () => void this.paste(item) }, 'Paste to session'),
        item.truncated ? h('span', { class: 'hint' }, `${item.length.toLocaleString()} characters, the first part is shown`) : null))
  }

  private async copy(item: ClipItem): Promise<void> {
    const ok = await api.appTools.clips.copy(item.id)
    toast(ok ? 'Copied from history.' : 'That clip is gone.', ok ? 'info' : 'error')
  }

  private async paste(item: ClipItem): Promise<void> {
    const text = await api.appTools.clips.text(item.id)
    if (text === null) return void toast('That clip is gone.')
    const sent = pasteIntoFocusedSession(text)
    if (sent) this.close(false)
    else toast('Focus a session first, then paste.', 'info')
  }

  private async confirmDelete(item: ClipItem): Promise<void> {
    if (this.confirming) return
    const name = clipName(item.preview)
    this.confirming = true
    const confirmed = await confirmDialog({ title: 'Delete this clip?', body: `"${name}" will be removed from the clipboard history.`, confirmLabel: `Delete "${name}"` })
    this.confirming = false
    if (confirmed) await api.appTools.clips.remove(item.id)
  }

  private async confirmClear(count: number): Promise<void> {
    if (count === 0 || this.confirming) return
    const noun = `${count} unpinned clip${count === 1 ? '' : 's'}`
    this.confirming = true
    const confirmed = await confirmDialog({ title: 'Clear unpinned clips?', body: `${noun} will be removed. Pinned clips stay.`, confirmLabel: `Clear ${noun}` })
    this.confirming = false
    if (confirmed) await api.appTools.clips.clearUnpinned()
  }
}

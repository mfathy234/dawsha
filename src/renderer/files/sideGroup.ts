import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { offerDiskConflict, hasDiskConflictHandler } from './diskConflict'
import type { FileDoc } from './fileDoc'
import { fileIcon } from './fileIcon'
import { baseName } from './filesUtil'

export interface SideGroupHooks {
  close(): void
  swap(): void
  /** The group's file changed state (a conflict resolved, a save): the view redraws. */
  changed(): void
  say(text: string): void
}

/** The second editor group: one file beside the main one, with a tab strip and a conflict bar of its own. */
export class SideGroup {
  readonly el = h('section', { class: 'files-group-side', id: 'files-group-side', 'aria-label': 'Editor to the side', hidden: true })
  readonly body = h('div', { class: 'files-group-body' })
  private doc: FileDoc | null = null
  private readonly conflictText = h('span', { class: 'files-conflict-text' }, 'This file changed on disk.')
  private readonly mergeButton = h('button', { class: 'btn small', type: 'button', id: 'files-group-merge', hidden: true, onClick: () => void this.merge() }, 'Merge…')
  private readonly reloadButton = h('button', { class: 'btn small', type: 'button', id: 'files-group-reload', onClick: () => void this.reload() }, 'Reload theirs')
  private readonly keepButton = h('button', { class: 'btn small', type: 'button', id: 'files-group-keep', onClick: () => void this.keep() }, 'Keep mine (overwrite)')
  readonly conflict = h('div', { class: 'files-conflict files-group-conflict', id: 'files-group-conflict', role: 'alert', hidden: true }, this.conflictText, this.mergeButton, this.reloadButton, this.keepButton)
  private readonly tab = h('div', { class: 'files-group-tab-item', id: 'files-group-tab', role: 'tab', 'aria-selected': 'true' })
  private readonly swapButton = h('button', { class: 'icon-btn', type: 'button', id: 'files-group-swap', 'aria-label': 'Swap with the main editor', title: 'Swap with the main editor', onClick: () => this.hooks.swap() }, icon(ICONS.compare))
  private readonly head = h('div', { class: 'files-group-tabs', role: 'tablist', 'aria-label': 'Editor to the side' }, this.tab, h('span', { class: 'spacer' }), this.swapButton)

  constructor(private readonly hooks: SideGroupHooks) {
    this.el.append(this.head, this.conflict, this.body)
  }

  /** Shows the file in the group, or hides the group when there is none. */
  render(doc: FileDoc | null): void {
    this.doc = doc
    this.el.hidden = doc === null
    if (!doc) return
    if (doc.host.parentElement !== this.body) this.body.append(doc.host)
    const name = baseName(doc.path)
    this.tab.title = doc.path
    this.tab.classList.toggle('dirty', doc.dirty)
    this.tab.replaceChildren(
      fileIcon(doc.path),
      h('span', { class: 'files-group-tab-name' }, name),
      ...(doc.dirty ? [h('span', { class: 'files-dot', title: 'Unsaved changes', 'aria-label': 'Unsaved changes' }, '•')] : []),
      h('button', { class: 'files-group-tab-close', type: 'button', id: 'files-group-close', 'aria-label': `Close ${name} at the side`, title: `Close ${name} at the side`, onClick: () => this.hooks.close() },
        icon('<svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"><path d="M18 6L6 18M6 6l12 12"/></svg>')))
    this.conflict.hidden = !doc.conflict
    this.conflictText.textContent = doc.gone ? `${name} was deleted on disk.` : `${name} changed on disk.`
    this.reloadButton.hidden = doc.gone
    this.mergeButton.hidden = doc.gone || !hasDiskConflictHandler()
    this.keepButton.textContent = doc.gone ? 'Keep mine (recreate)' : 'Keep mine (overwrite)'
  }

  private async reload(): Promise<void> {
    await this.doc?.reload()
    this.hooks.changed()
  }

  private async keep(): Promise<void> {
    await this.doc?.overwrite()
    this.hooks.changed()
  }

  private async merge(): Promise<void> {
    const snapshot = await this.doc?.conflictSnapshot()
    if (!snapshot) {
      this.hooks.say("Can't read the file on disk to merge it.")
      return
    }
    offerDiskConflict(snapshot)
  }
}

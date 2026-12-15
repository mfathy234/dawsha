import { h, icon } from '../dom'
import { ICONS } from '../icons'
import type { FileDoc } from './fileDoc'
import { fileIcon } from './fileIcon'
import { baseName } from './filesUtil'

export interface SideGroupHooks {
  close(): void
  swap(): void
}

/** The second editor group: one file beside the main one, with its own header. */
export class SideGroup {
  readonly el = h('section', { class: 'files-group-side', id: 'files-group-side', 'aria-label': 'Editor to the side', hidden: true })
  readonly body = h('div', { class: 'files-group-body' })
  private readonly name = h('span', { class: 'files-group-name' })
  private readonly dirty = h('span', { class: 'files-dot', 'aria-label': 'Unsaved changes', hidden: true }, '•')
  private readonly swapButton = h('button', { class: 'icon-btn', type: 'button', id: 'files-group-swap', 'aria-label': 'Swap with the main editor', title: 'Swap with the main editor', onClick: () => this.hooks.swap() }, icon(ICONS.compare))
  private readonly closeButton = h('button', { class: 'icon-btn', type: 'button', id: 'files-group-close', 'aria-label': 'Close the editor to the side', title: 'Close the editor to the side', onClick: () => this.hooks.close() }, icon(ICONS.close))
  private readonly head = h('div', { class: 'files-group-head' }, this.name, this.dirty, h('span', { class: 'spacer' }), this.swapButton, this.closeButton)

  constructor(private readonly hooks: SideGroupHooks) {
    this.el.append(this.head, this.body)
  }

  /** Shows the file in the group, or hides the group when there is none. */
  render(doc: FileDoc | null): void {
    this.el.hidden = doc === null
    if (!doc) return
    if (doc.host.parentElement !== this.body) this.body.append(doc.host)
    const name = baseName(doc.path)
    this.name.replaceChildren(fileIcon(doc.path), name)
    this.name.title = doc.path
    this.dirty.hidden = !doc.dirty
    this.closeButton.setAttribute('aria-label', `Close ${name} at the side`)
    this.closeButton.title = `Close ${name} at the side`
  }
}

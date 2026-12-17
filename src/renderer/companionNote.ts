import { h } from './dom'

export interface NoteAction { label: string; primary?: boolean; run: () => void }
export interface NoteSpec { id: string; priority: number; title?: string; lines: readonly string[]; actions: readonly NoteAction[]; ttlMs?: number }

/** A small card above Pip: its question, recap or nudge. One shows at a time; a higher priority replaces a lower one. */
export class CompanionNote {
  readonly el = h('div', { class: 'companion-note', id: 'companion-note', role: 'group', hidden: true })
  private spec: NoteSpec | null = null
  private timer: number | undefined
  private signature = ''

  get id(): string | null { return this.spec?.id ?? null }
  get priority(): number { return this.spec?.priority ?? 0 }

  show(spec: NoteSpec): boolean {
    if (this.spec && this.spec.id !== spec.id && this.spec.priority > spec.priority) return false
    const signature = JSON.stringify([spec.id, spec.title, spec.lines, spec.actions.map((action) => action.label)])
    const same = !this.el.hidden && signature === this.signature
    this.spec = spec
    if (same) return true
    this.signature = signature
    this.el.dataset.note = spec.id
    this.el.setAttribute('aria-label', spec.title ?? spec.lines[0] ?? 'Pip')
    const done = (run: () => void) => (): void => { this.hide(spec.id); run() }
    this.el.replaceChildren(
      ...(spec.title ? [h('b', { class: 'companion-note-title' }, spec.title)] : []),
      ...(spec.lines.length > 0 ? [h('ul', { class: 'companion-note-lines' }, ...spec.lines.map((line) => h('li', {}, line)))] : []),
      h('div', { class: 'companion-note-actions' }, ...spec.actions.map((action, index) => h('button', { type: 'button', class: `btn small${action.primary ? ' primary' : ' ghost'}`, 'data-note-action': String(index), onClick: done(action.run) }, action.label)))
    )
    this.el.hidden = false
    window.clearTimeout(this.timer)
    this.timer = spec.ttlMs ? window.setTimeout(() => this.hide(spec.id), spec.ttlMs) : undefined
    return true
  }

  hide(id?: string): void {
    if (!this.spec || (id !== undefined && this.spec.id !== id)) return
    window.clearTimeout(this.timer)
    this.timer = undefined
    this.spec = null
    this.signature = ''
    this.el.hidden = true
    this.el.replaceChildren()
  }
}

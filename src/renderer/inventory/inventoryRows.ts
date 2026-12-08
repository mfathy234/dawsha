/** The row system shared by the In this chat cards: a lead column, a text column and a right column. */
import { h, icon } from '../dom'
import { ICONS } from '../icons'

/** The lead column of a row: a glyph or a state mark, the same width in every card. */
export const lead = (...content: (Node | string | null)[]): HTMLElement => h('span', { class: 'inv-rw-l' }, ...content)

/** A glyph in the lead column; hidden from screen readers unless it carries a state (then give it a label). */
export const leadIcon = (svg: string, tone = '', label = ''): HTMLElement =>
  h('span', { class: `inv-gl${tone ? ` ${tone}` : ''}`, ...(label ? { role: 'img', 'aria-label': label } : { 'aria-hidden': 'true' }) }, icon(svg))

export const spinner = (label: string): HTMLElement => h('span', { class: 'inv-gl-spin', role: 'img', 'aria-label': label })

export const ring = (label: string): HTMLElement => h('span', { class: 'inv-gl-todo', role: 'img', 'aria-label': label })

/** The text column: a name, and under it (or beside it, when compact) a quiet second line. */
export const textColumn = (name: HTMLElement, meta: HTMLElement | null): HTMLElement => h('span', { class: 'inv-rw-t' }, name, meta)

export const rowName = (text: string, extra = ''): HTMLElement => h('span', { class: `inv-rw-n${extra ? ` ${extra}` : ''}`, dir: 'auto', title: text }, text)

export const rowMeta = (...content: (Node | string | null)[]): HTMLElement => h('span', { class: 'inv-rw-m', dir: 'auto' }, ...content)

/** The three dots at the end of a row; shown on hover or focus. */
export function moreButton(className: string, label: string, onClick: () => void): HTMLButtonElement {
  return h('button', { class: `inv-rw-more ${className}`, type: 'button', 'aria-haspopup': 'menu', 'aria-label': label, onClick }, icon(ICONS.more))
}

/** The one empty-state voice: a short grey sentence. */
export const empty = (text: string): HTMLElement => h('p', { class: 'inv-quiet inv-empty' }, text)

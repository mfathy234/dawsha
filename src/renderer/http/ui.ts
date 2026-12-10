import { h, icon } from '../dom'

type Kids = (Node | string | null | undefined | false)[]

export const hxButton = (label: string | Node, onClick: (event: MouseEvent) => void, extra = '', attrs: Record<string, string | boolean> = {}): HTMLButtonElement =>
  h('button', { class: `hx-btn ${extra}`.trim(), type: 'button', onClick: onClick as EventListener, ...attrs }, label)

export const hxGhost = (label: string | Node | Kids, onClick: (event: MouseEvent) => void, extra = '', attrs: Record<string, string | boolean> = {}): HTMLButtonElement =>
  h('button', { class: `hx-ghost ${extra}`.trim(), type: 'button', onClick: onClick as EventListener, ...attrs }, ...(Array.isArray(label) ? label : [label]))

export const hxIconButton = (label: string, svg: string, onClick: (event: MouseEvent) => void, on = false, attrs: Record<string, string | boolean> = {}): HTMLButtonElement =>
  h('button', { class: `hx-icon${on ? ' on' : ''}`, type: 'button', 'aria-label': label, title: label, 'aria-pressed': on ? 'true' : undefined, onClick: onClick as EventListener, ...attrs }, icon(svg))

export const hxPrimary = (label: Kids, onClick: () => void, attrs: Record<string, string | boolean> = {}): HTMLButtonElement => h('button', { class: 'hx-primary', type: 'button', onClick, ...attrs }, ...label)

export const kbd = (text: string): HTMLElement => h('span', { class: 'hx-kb' }, text)

export function hxCheck(on: boolean, label: string, onChange: (value: boolean) => void): HTMLButtonElement {
  return h('button', { class: `hx-check${on ? ' on' : ''}`, type: 'button', role: 'checkbox', 'aria-checked': String(on), 'aria-label': label, onClick: () => onChange(!on) })
}

export function hxToggle(on: boolean, label: string, onChange: (value: boolean) => void): HTMLButtonElement {
  return h('button', { class: `hx-toggle${on ? ' on' : ''}`, type: 'button', role: 'switch', 'aria-checked': String(on), 'aria-label': label, onClick: () => onChange(!on) })
}

export function hxRadio(on: boolean, label: string, onPick: () => void): HTMLButtonElement {
  return h('button', { class: `hx-radio${on ? ' on' : ''}`, type: 'button', role: 'radio', 'aria-checked': String(on), onClick: onPick }, h('i'), label)
}

export function segment<T extends string>(items: readonly { id: T; label: string }[], current: T, onPick: (id: T) => void): HTMLElement {
  return h('div', { class: 'hx-chip-seg', role: 'group' }, ...items.map((item) => h('button', { class: item.id === current ? 'on' : '', type: 'button', 'aria-pressed': String(item.id === current), onClick: () => onPick(item.id) }, item.label)))
}

export function textField(value: string, onInput: (value: string) => void, attrs: Record<string, string> = {}, onCommit?: (value: string) => void): HTMLInputElement {
  const input = h('input', { class: 'hx-cell', type: 'text', value, spellcheck: 'false', autocomplete: 'off', dir: 'auto', ...attrs })
  input.addEventListener('input', () => onInput(input.value))
  if (onCommit) input.addEventListener('change', () => onCommit(input.value))
  return input
}

export const empty = (title: string, text: string, ...actions: Node[]): HTMLElement =>
  h('div', { class: 'hx-empty' }, h('div', {}, h('h3', {}, title), h('p', {}, text), actions.length > 0 ? h('div', { class: 'hx-row' }, ...actions) : null))

export const hint = (text: string): HTMLElement => h('div', { class: 'hx-hint' }, text)

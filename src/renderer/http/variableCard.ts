import { placeMenu } from '../../shared/menuPlacement'
import { hitValue, type VariableHit, type VariableTarget } from '../../shared/http/variableScope'
import { h, icon } from '../dom'
import { HX } from './httpIcons'
import { activeVariableContext, addVariable, isSecretHit, newVariableTarget, saveVariableValue, scopeOf, type VariableContext } from './variableEdit'

const SHOW_DELAY_MS = 300
const HIDE_DELAY_MS = 250

interface OpenCard {
  el: HTMLElement
  name: string
  editing: boolean
  context: VariableContext
  cleanup: () => void
}

let open: OpenCard | null = null
let showTimer = 0
let hideTimer = 0

function scopeLabel(hit: VariableHit): string {
  switch (hit.source) {
    case 'environment':
      return `From the ${hit.environment.name} environment`
    case 'collection':
      return `From the ${hit.collection.name} collection`
    case 'globals':
      return 'From globals'
    case 'built-in':
      return 'Built in, a new value on every send'
    default:
      return 'Not defined'
  }
}

const targetName = (target: VariableTarget): string => (target.kind === 'environment' ? target.environment.name : target.kind === 'collection' ? target.collection.name : 'globals')

export function closeVariableCard(): void {
  window.clearTimeout(showTimer)
  window.clearTimeout(hideTimer)
  if (!open) return
  const current = open
  open = null
  current.cleanup()
  current.el.remove()
}

function place(el: HTMLElement, rect: DOMRect): void {
  const spot = placeMenu(rect, el.offsetWidth, el.offsetHeight, window.innerWidth, window.innerHeight, 6)
  el.style.left = `${spot.left}px`
  el.style.top = `${spot.top}px`
}

function editor(card: OpenCard, name: string, secret: boolean, initial: string, commit: (value: string) => Promise<boolean>, label: string): HTMLElement {
  const input = h('input', { class: 'hx-cell hx-vc-input', type: secret ? 'password' : 'text', value: initial, spellcheck: 'false', autocomplete: 'off', dir: 'ltr', 'aria-label': `Value of ${name}`, placeholder: secret ? 'New value' : 'Value' })
  const save = async (): Promise<void> => {
    if (await commit(input.value)) closeVariableCard()
  }
  input.addEventListener('keydown', (event) => {
    if (event.key === 'Enter' && !event.isComposing) { event.preventDefault(); void save() }
    if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); closeVariableCard() }
  })
  card.editing = true
  requestAnimationFrame(() => { input.focus(); input.select() })
  return h('div', { class: 'hx-vc-edit' }, input, h('button', { class: 'hx-btn small', type: 'button', id: 'hx-vc-save', onClick: () => void save() }, label))
}

function render(card: OpenCard, rect: DOMRect): void {
  const { name, context } = card
  const hit = scopeOf(name, context)
  const secret = isSecretHit(hit, name)
  const value = hitValue(hit)
  const shown = hit.source === 'unset' || hit.source === 'built-in'
    ? h('span', { class: 'hx-muted' }, hit.source === 'unset' ? 'No value in this environment.' : 'Filled in when the request is sent.')
    : h('span', { class: 'hx-vc-value hx-mono' }, secret ? '••••••••' : value === '' || value === null ? '(empty)' : value)
  const body = h('div', { class: 'hx-vc-body' }, shown)
  const target = newVariableTarget(context)
  const source = scopeLabel(hit)
  const addLabel = `Add to ${targetName(target)}`
  const action = hit.source === 'unset'
    ? h('button', { class: 'hx-ghost small', type: 'button', id: 'hx-vc-add', title: addLabel, onClick: (event: Event) => { body.replaceChildren(editor(card, name, false, '', (text) => addVariable(name, text, context), 'Add')); (event.currentTarget as HTMLElement).hidden = true; place(card.el, rect) } }, icon(HX.plus), h('span', { class: 'hx-vc-action-label' }, addLabel))
    : hit.source === 'built-in'
      ? null
      : h('button', { class: 'hx-ghost small', type: 'button', id: 'hx-vc-edit', 'aria-label': `Edit ${name}`, onClick: (event: Event) => { body.replaceChildren(editor(card, name, secret, secret ? '' : (value ?? ''), (text) => saveVariableValue(name, text, context), 'Save')); (event.currentTarget as HTMLElement).hidden = true; place(card.el, rect) } }, icon(HX.pencil), 'Edit')
  card.el.replaceChildren(
    h('div', { class: 'hx-vc-head' }, h('span', { class: 'hx-vc-name hx-mono' }, name), secret ? h('span', { class: 'hx-muted' }, 'secret') : null),
    body,
    h('div', { class: 'hx-vc-foot' }, h('span', { class: `hx-vc-scope${hit.source === 'unset' ? ' unset' : ''}`, title: source }, source), action)
  )
}

function show(name: string, anchor: () => DOMRect, context: VariableContext): void {
  closeVariableCard()
  const rect = anchor()
  const el = h('div', { class: 'popover hx-menu hx-varcard', role: 'dialog', 'aria-label': `Variable ${name}`, dir: 'ltr' })
  const onDown = (event: Event): void => { if (!el.contains(event.target as Node)) closeVariableCard() }
  const onKey = (event: KeyboardEvent): void => { if (event.key === 'Escape') closeVariableCard() }
  const card: OpenCard = { el, name, editing: false, context, cleanup: () => { document.removeEventListener('mousedown', onDown, true); document.removeEventListener('keydown', onKey, true) } }
  el.addEventListener('mouseenter', () => window.clearTimeout(hideTimer))
  el.addEventListener('mouseleave', () => leaveVariable())
  document.addEventListener('mousedown', onDown, true)
  document.addEventListener('keydown', onKey, true)
  open = card
  render(card, rect)
  document.body.append(el)
  place(el, rect)
}

export function hoverVariable(name: string, anchor: () => DOMRect, context: VariableContext = activeVariableContext()): void {
  window.clearTimeout(hideTimer)
  if (open?.name === name) return
  if (open?.editing) return
  window.clearTimeout(showTimer)
  showTimer = window.setTimeout(() => show(name, anchor, context), SHOW_DELAY_MS)
}

export function leaveVariable(): void {
  window.clearTimeout(showTimer)
  if (!open || open.editing) return
  window.clearTimeout(hideTimer)
  hideTimer = window.setTimeout(closeVariableCard, HIDE_DELAY_MS)
}

export const variableCardOpen = (): string | null => open?.name ?? null

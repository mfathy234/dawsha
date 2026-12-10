import { h } from '../dom'
import { hoverVariable, leaveVariable } from './variableCard'
import { activeVariableContext, isDefinedVariable, type VariableContext } from './variableEdit'
import { splitVariables } from './variableTokens'

const SYNC_EVENTS = ['scroll', 'keydown', 'keyup', 'mouseup', 'select', 'focus', 'blur'] as const

function spanUnder(inner: HTMLElement, x: number, y: number): HTMLElement | null {
  for (const span of inner.querySelectorAll<HTMLElement>('[data-var]')) {
    const box = span.getBoundingClientRect()
    if (x >= box.left && x <= box.right && y >= box.top - 3 && y <= box.bottom + 3) return span
  }
  return null
}

/** Wraps a one-line input so its {{variables}} show coloured (defined or not) and open the variable card on hover. */
export function variableField(input: HTMLInputElement, context: () => VariableContext = activeVariableContext): HTMLElement {
  const inner = h('span', { class: 'hx-vf-text' })
  const mirror = h('div', { class: 'hx-vf-mirror', 'aria-hidden': 'true', dir: input.dir || 'auto' }, inner)
  const wrap = h('div', { class: 'hx-vf' }, mirror, input)
  const sync = (): void => { inner.style.transform = `translateX(${-input.scrollLeft}px)` }
  const paint = (): void => {
    const parts = splitVariables(input.value)
    const scope = context()
    const has = parts.some((part) => part.name !== null)
    wrap.classList.toggle('has-vars', has)
    inner.replaceChildren(...(has ? parts.map((part) => (part.name === null ? document.createTextNode(part.text) : h('span', { class: `hx-v${isDefinedVariable(part.name, scope) ? '' : ' unset'}`, 'data-var': part.name }, part.text))) : []))
    sync()
  }
  input.addEventListener('input', paint)
  for (const type of SYNC_EVENTS) input.addEventListener(type, () => requestAnimationFrame(sync))
  input.addEventListener('mousemove', (event) => {
    if (!wrap.classList.contains('has-vars')) return
    const span = spanUnder(inner, event.clientX, event.clientY)
    if (span?.dataset.var) hoverVariable(span.dataset.var, () => span.getBoundingClientRect(), context())
    else leaveVariable()
  })
  input.addEventListener('mouseleave', () => leaveVariable())
  paint()
  return wrap
}

import { h } from '../dom'
import { httpUi, type Scope } from './httpState'

let visible = false
const refreshers = new Set<() => void>()

export function setHttpVisible(next: boolean): void {
  if (next && !visible) {
    visible = true
    for (const refresh of [...refreshers]) refresh()
  } else visible = next
}

export const isHttpVisible = (): boolean => visible

export function region(tag: 'div' | 'section' | 'aside' | 'nav' | 'header', className: string, scopes: readonly Scope[], render: (el: HTMLElement) => void): HTMLElement {
  const el = h(tag, { class: className })
  let dirty = true
  const refresh = (): void => {
    dirty = false
    render(el)
  }
  httpUi.subscribe((changed) => {
    if (!scopes.some((scope) => changed.has(scope))) return
    if (!visible) {
      dirty = true
      return
    }
    refresh()
  })
  refreshers.add(() => {
    if (dirty || el.childElementCount === 0) refresh()
  })
  if (visible) refresh()
  return el
}

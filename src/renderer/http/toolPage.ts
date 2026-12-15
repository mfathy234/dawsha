import { h } from '../dom'
import { httpUi, type HttpPage } from './httpState'
import { sectionSlot } from './sectionTabs'
import './toolPages.css'

/** A section whose content is built the first time it is shown, so the editors behind it cost nothing until then. */
export function lazyToolPage(id: HttpPage, className: string, build: () => HTMLElement): HTMLElement {
  const el = h('div', { class: `${className} hx-sectioned` }, sectionSlot())
  let built = false
  const show = (): void => {
    if (built || httpUi.state.page !== id) return
    built = true
    el.append(build())
  }
  httpUi.subscribe(show)
  show()
  return el
}

export const debounced = (action: () => void, ms = 150): (() => void) => {
  let timer: number | undefined
  return () => {
    window.clearTimeout(timer)
    timer = window.setTimeout(action, ms)
  }
}

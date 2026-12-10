import { CHAT_TEXT } from '../../shared/chatStrings'
import { h } from '../dom'

let current: { close: () => void } | null = null

/** A diagram large over the window, in the same overlay the chat pictures use. Esc or a click outside closes it. */
export function openDiagramLightbox(url: string): void {
  current?.close()
  const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null
  const stage = h('div', { class: 'chat-lightbox-stage' }, h('img', { class: 'chat-lightbox-img chat-diagram-large', src: url, alt: CHAT_TEXT.diagramLabel, draggable: false }))
  const bar = h('div', { class: 'chat-lightbox-bar' }, h('span', { class: 'chat-lightbox-caption' }, CHAT_TEXT.diagramLabel), h('button', { class: 'chat-btn', type: 'button', onClick: () => close() }, CHAT_TEXT.close))
  const overlay = h('div', { class: 'chat-lightbox', role: 'dialog', 'aria-modal': 'true', 'aria-label': CHAT_TEXT.diagramLabel, tabindex: '-1' }, stage, bar)
  const onKey = (event: KeyboardEvent): void => {
    if (event.key !== 'Escape') return
    event.preventDefault()
    event.stopPropagation()
    close()
  }
  function close(): void {
    document.removeEventListener('keydown', onKey, true)
    overlay.remove()
    if (current?.close === close) current = null
    opener?.focus()
  }
  overlay.addEventListener('mousedown', (event) => {
    if (event.target === overlay || event.target === stage) close()
  })
  document.addEventListener('keydown', onKey, true)
  document.body.append(overlay)
  current = { close }
  overlay.focus()
}

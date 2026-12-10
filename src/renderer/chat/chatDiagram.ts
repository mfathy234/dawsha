import type { ChatDiagramKind } from '../../shared/chatDiagram'
import { CHAT_TEXT } from '../../shared/chatStrings'
import { api } from '../api'
import { toast } from '../components/toast'
import { h } from '../dom'
import { currentBundle, onThemeChange } from '../themeManager'
import { paintDiagram } from './chatDiagramPaint'
import { openDiagramLightbox } from './chatDiagramLightbox'
import { describeFailure, drawDiagram, drawnAlready, type Drawn, type Painter } from './diagramCache'
import './chatDiagram.css'

interface Live {
  el: HTMLElement
  kind: ChatDiagramKind
  redraw(): void
}

const live = new Set<Live>()
let watching = false

function watchTheme(): void {
  if (watching) return
  watching = true
  onThemeChange(() => {
    for (const entry of [...live]) {
      if (!entry.el.isConnected) live.delete(entry)
      else if (entry.kind === 'mermaid') entry.redraw()
    }
  })
}

const isDark = (): boolean => currentBundle().theme.kind === 'dark'
const svgUrl = (svg: string): string => `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`

async function savePng(svg: string): Promise<void> {
  const image = new Image()
  image.src = svgUrl(svg)
  await image.decode()
  const width = image.naturalWidth || 1200
  const height = image.naturalHeight || 800
  const shrink = Math.min(1, 8192 / width, 8192 / height, Math.sqrt(24_000_000 / (width * height)))
  const canvas = document.createElement('canvas')
  canvas.width = Math.max(1, Math.round(width * shrink))
  canvas.height = Math.max(1, Math.round(height * shrink))
  const context = canvas.getContext('2d')
  if (!context) throw new Error(CHAT_TEXT.diagramSaveFailed)
  context.fillStyle = currentBundle().theme.app.surface
  context.fillRect(0, 0, canvas.width, canvas.height)
  context.drawImage(image, 0, 0, canvas.width, canvas.height)
  const result = await api.diagramSave('diagram', svg, canvas.toDataURL('image/png'))
  if (!result.ok) throw new Error(result.error)
}

/**
 * A complete diagram block of a reply, drawn as an image. While it waits (off screen) or after it failed, the source shows instead.
 * The drawing is cached by kind, theme and text, so the feed re-rendering never draws it twice.
 */
export function chatDiagram(kind: ChatDiagramKind, text: string, paint: Painter = paintDiagram): HTMLElement {
  const root = h('div', { class: 'chat-codewrap chat-diagram', 'data-kind': kind })
  let drawn: Drawn | undefined
  let showSource = false
  let started = false

  const source = (): HTMLElement => h('pre', { class: 'chat-code', dir: 'ltr' }, text)
  const toggle = h('button', { class: 'chat-text-btn', type: 'button', onClick: () => { showSource = !showSource; paintView() } })
  const bar = h('div', { class: 'chat-diagram-bar' },
    toggle,
    h('button', { class: 'chat-text-btn', type: 'button', onClick: () => void api.writeClipboard(text).then(() => toast(CHAT_TEXT.copied, 'info'), () => toast(CHAT_TEXT.copyFailed, 'error')) }, CHAT_TEXT.copy))
  const save = h('button', { class: 'chat-text-btn', type: 'button', onClick: () => { if (drawn?.ok) void savePng(drawn.svg).catch((error: Error) => toast(error.message || CHAT_TEXT.diagramSaveFailed, 'error')) } }, CHAT_TEXT.diagramSave)

  function paintView(): void {
    toggle.textContent = showSource ? CHAT_TEXT.diagramShow : CHAT_TEXT.diagramSource
    toggle.hidden = !drawn?.ok
    save.hidden = !drawn?.ok
    if (drawn?.ok && !showSource) {
      const picture = h('img', { class: 'chat-diagram-img', src: svgUrl(drawn.svg), alt: CHAT_TEXT.diagramLabel, draggable: false })
      const stage = h('button', { class: 'chat-diagram-stage', type: 'button', title: CHAT_TEXT.diagramEnlarge, 'aria-label': CHAT_TEXT.diagramEnlarge, onClick: () => { if (drawn?.ok) openDiagramLightbox(svgUrl(drawn.svg)) } }, picture)
      root.replaceChildren(stage, bar)
      return
    }
    root.replaceChildren(source(), ...(drawn && !drawn.ok ? [h('p', { class: 'chat-quiet chat-diagram-note', role: 'status', dir: 'auto' }, describeFailure(drawn))] : []), bar)
  }

  async function draw(): Promise<void> {
    const result = await drawDiagram(kind, isDark(), text, paint)
    if (result.ok === false && result.reason === 'superseded') return
    drawn = result
    paintView()
  }

  function start(): void {
    if (started) return
    started = true
    void draw()
  }

  bar.append(save)
  drawn = drawnAlready(kind, isDark(), text)
  paintView()
  if (drawn) started = true
  else if (typeof IntersectionObserver === 'function') {
    const observer = new IntersectionObserver((entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) return
      observer.disconnect()
      start()
    })
    observer.observe(root)
  } else start()

  watchTheme()
  live.add({ el: root, kind, redraw: () => { drawn = drawnAlready(kind, isDark(), text); if (drawn) paintView(); else void draw() } })
  return root
}

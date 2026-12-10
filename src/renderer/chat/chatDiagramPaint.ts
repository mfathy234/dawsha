import { sanitizeDiagramSvg, type DiagramResult } from '../../shared/diagrams'
import type { ChatDiagramKind } from '../../shared/chatDiagram'
import { api } from '../api'
import { renderMermaid } from '../files/diagramView'

/** Mermaid gives width 100%. Intrinsic sizes from the viewBox let an image of it fit, scale and export whole. */
export function withIntrinsicSize(svg: string): string {
  const root = new DOMParser().parseFromString(svg, 'image/svg+xml').documentElement
  const box = root.getAttribute('viewBox')?.trim().split(/[\s,]+/).map(Number)
  if (root.localName !== 'svg' || box?.length !== 4 || !box.every(Number.isFinite) || box[2] <= 0 || box[3] <= 0) return svg
  root.setAttribute('width', String(box[2]))
  root.setAttribute('height', String(box[3]))
  ;(root as unknown as SVGElement).style.removeProperty('max-width')
  return new XMLSerializer().serializeToString(root)
}

function finish(svg: string): DiagramResult {
  const clean = sanitizeDiagramSvg(svg)
  return clean ? { ok: true, svg: withIntrinsicSize(clean) } : { ok: false, error: 'The diagram came back empty.', reason: 'render' }
}

/** The one place a chat diagram is drawn: Mermaid here in the window, PlantUML through the main process. */
export async function paintDiagram(kind: ChatDiagramKind, text: string, dark: boolean): Promise<DiagramResult> {
  if (kind === 'mermaid') return finish(await renderMermaid(text, dark, () => true))
  const status = await api.diagramStatus()
  if (!status.java) return { ok: false, error: 'Install Java to see this diagram', reason: 'java' }
  if (!status.jar) return { ok: false, error: 'Download PlantUML to see this diagram', reason: 'jar' }
  const result = await api.diagramRenderText(text)
  return result.ok ? finish(result.svg) : result
}

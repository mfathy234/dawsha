import type { DiagramResult } from '../../shared/diagrams'
import { CHAT_TEXT } from '../../shared/chatStrings'
import { diagramCacheKey, type ChatDiagramKind } from '../../shared/chatDiagram'
import { LruCache } from './lruCache'

export type Drawn = { ok: true; svg: string } | { ok: false; error: string; reason?: 'java' | 'jar' | 'superseded' }
export type Painter = (kind: ChatDiagramKind, text: string, dark: boolean) => Promise<DiagramResult>

const MAX_DIAGRAMS = 60

const settled = new LruCache<Drawn>(MAX_DIAGRAMS)
const running = new Map<string, Promise<Drawn>>()

/** What a diagram already drew as, so a re-render of the feed builds it at once without drawing again. */
export function drawnAlready(kind: ChatDiagramKind, dark: boolean, text: string): Drawn | undefined {
  return settled.get(diagramCacheKey(kind, dark, text))
}

/** Draws once per kind, theme and text. Callers asking for the same diagram while it draws share one run. A failure is kept too, so a broken block is not retried on every update. */
export function drawDiagram(kind: ChatDiagramKind, dark: boolean, text: string, paint: Painter): Promise<Drawn> {
  const key = diagramCacheKey(kind, dark, text)
  const done = settled.get(key)
  if (done) return Promise.resolve(done)
  const active = running.get(key)
  if (active) return active
  const run = paint(kind, text, dark)
    .then((result): Drawn => (result.ok ? { ok: true, svg: result.svg } : { ok: false, error: result.error, ...(result.reason === 'java' || result.reason === 'jar' || result.reason === 'superseded' ? { reason: result.reason } : {}) }))
    .catch((error): Drawn => ({ ok: false, error: error instanceof Error ? error.message : 'Could not draw this diagram.' }))
    .then((result) => {
      running.delete(key)
      if (result.ok || result.reason !== 'superseded') settled.set(key, result)
      return result
    })
  running.set(key, run)
  return run
}

export function forgetDrawnDiagrams(): void {
  running.clear()
  settled.clear()
}

/** The one quiet line shown under the source when a diagram could not be drawn. */
export function describeFailure(drawn: Drawn & { ok: false }): string {
  if (drawn.reason === 'java') return CHAT_TEXT.diagramNoJava
  if (drawn.reason === 'jar') return CHAT_TEXT.diagramNoJar
  return CHAT_TEXT.diagramFailed(drawn.error.split('\n')[0].slice(0, 200))
}

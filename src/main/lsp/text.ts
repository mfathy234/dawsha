import type { LspContentChange, LspPosition } from '../../shared/lsp'

function lineStarts(text: string): number[] {
  const starts = [0]
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i)
    if (code === 13) {
      if (text.charCodeAt(i + 1) === 10) i++
      starts.push(i + 1)
    } else if (code === 10) starts.push(i + 1)
  }
  return starts
}

function offsetAt(text: string, starts: readonly number[], position: LspPosition): number {
  if (position.line >= starts.length) return text.length
  const start = starts[position.line]
  const end = position.line + 1 < starts.length ? starts[position.line + 1] : text.length
  return Math.min(start + Math.max(0, position.character), end)
}

/** Applies LSP content changes in order, the way a server does, so the host can keep the text a restarted server needs. */
export function applyContentChanges(text: string, changes: readonly LspContentChange[]): string {
  let current = text
  for (const change of changes) {
    if (!change.range) { current = change.text; continue }
    const starts = lineStarts(current)
    const from = offsetAt(current, starts, change.range.start)
    const to = offsetAt(current, starts, change.range.end)
    current = current.slice(0, from) + change.text + current.slice(Math.max(from, to))
  }
  return current
}

/** Servers write the same file URI in different ways (`c:` or `C:`, `%3A` or `:`); documents are looked up by this form. */
export const normalizeUri = (uri: string): string => uri.replace(/^file:\/\/\/([A-Za-z])(?::|%3A)/i, (_match, drive: string) => `file:///${drive.toLowerCase()}:`)

import { api } from '../../api'
import { toast } from '../../components/toast'
import type { FileEdits, LspTextEdit } from '../lsp/lspMap'
import { resolveLspFile } from '../lsp/lspWorkspace'

const lineStarts = (text: string): number[] => {
  const starts = [0]
  for (let index = 0; index < text.length; index += 1) {
    const code = text.charCodeAt(index)
    if (code === 13 && text.charCodeAt(index + 1) === 10) index += 1
    if (code === 10 || code === 13) starts.push(index + 1)
  }
  return starts
}

/** Applies language server edits (0-based lines and characters) to text; edits are applied from the end so offsets stay valid. */
export function applyTextEdits(text: string, edits: readonly LspTextEdit[]): string {
  const starts = lineStarts(text)
  const offset = (line: number, character: number): number => {
    if (line >= starts.length) return text.length
    return Math.min(starts[Math.max(line, 0)] + character, line + 1 < starts.length ? starts[line + 1] : text.length)
  }
  const ranged = edits.map((edit) => ({ from: offset(edit.range.start.line, edit.range.start.character), to: offset(edit.range.end.line, edit.range.end.character), text: edit.newText }))
  ranged.sort((a, b) => b.from - a.from || b.to - a.to)
  return ranged.reduce((next, edit) => next.slice(0, edit.from) + edit.text + next.slice(edit.to), text)
}

/** Writes the edits a rename or code action makes to files that are not open in an editor. */
export async function applyExternalEdits(files: FileEdits[]): Promise<void> {
  for (const file of files) {
    const fsPath = decodeURIComponent(new URL(file.uri).pathname).replace(/^\/(?=[a-z]:)/i, '')
    const context = resolveLspFile(fsPath)
    if (!context) continue
    const current = await api.projectFile(context.folder, context.path)
    if (!current.ok || current.text === null || current.truncated) {
      toast(`${context.path} could not be changed: it is not a text file Dawsha can read.`)
      continue
    }
    const written = await api.writeProjectFile(context.folder, context.path, applyTextEdits(current.text, file.edits), current.mtimeMs)
    if (!written.ok) toast(`${context.path} was not changed: ${written.error}`)
  }
}

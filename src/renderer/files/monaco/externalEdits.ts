import { api } from '../../api'
import { toast } from '../../components/toast'
import type { FileEdits } from '../lsp/lspMap'
import { applyTextEdits } from './textEdits'
import { resolveLspFile } from '../lsp/lspWorkspace'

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

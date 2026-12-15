import { api } from '../../api'
import { toast } from '../../components/toast'
import type { FileEdits } from '../lsp/lspMap'
import { applyTextEdits } from './textEdits'
import { toRepoPath } from '../../../shared/projectPaths'
import { lspPrefixOf, resolveLspFile, type LspModelContext } from '../lsp/lspWorkspace'

/** The file a language-server URI names inside `folder`, or null when the URI is not a local `file:` URI or points outside that folder. */
export function externalTarget(uri: string, folder: string): LspModelContext | null {
  let parsed: URL
  try { parsed = new URL(uri) } catch { return null }
  if (parsed.protocol !== 'file:' || parsed.host !== '') return null
  let fsPath: string
  try { fsPath = decodeURIComponent(parsed.pathname) } catch { return null }
  fsPath = fsPath.replace(/^\/(?=[a-z]:)/i, '')
  if (fsPath.split(/[\\/]/).includes('..')) return null
  return resolveLspFile(fsPath, [folder])
}

/** Writes the edits a rename or code action makes to files that are not open in an editor, all or nothing, only inside `folder`. */
export async function applyExternalEdits(files: FileEdits[], folder: string): Promise<boolean> {
  const planned: Array<{ context: LspModelContext; repoPath: string; edits: FileEdits['edits'] }> = []
  for (const file of files) {
    const context = externalTarget(file.uri, folder)
    if (!context) {
      toast('A language server asked to change a file outside this project, so nothing was changed.')
      return false
    }
    planned.push({ context, repoPath: toRepoPath(lspPrefixOf(folder), context.path), edits: file.edits })
  }
  const writes: Array<{ context: LspModelContext; repoPath: string; text: string; mtimeMs: number }> = []
  for (const item of planned) {
    const current = await api.projectFile(folder, item.repoPath)
    if (!current.ok || current.text === null || current.truncated) {
      toast(`${item.context.path} could not be changed: it is not a text file Dawsha can read. Nothing was changed.`)
      return false
    }
    writes.push({ context: item.context, repoPath: item.repoPath, text: applyTextEdits(current.text, item.edits), mtimeMs: current.mtimeMs })
  }
  for (const item of writes) {
    const written = await api.writeProjectFile(folder, item.repoPath, item.text, item.mtimeMs)
    if (!written.ok) {
      toast(`${item.context.path} was not changed: ${written.error}`)
      return false
    }
  }
  return true
}

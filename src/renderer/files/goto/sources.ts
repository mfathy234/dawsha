import { lspLanguageFor } from '../../../shared/lsp'
import { GotoIndex, fileItems, type GotoItem } from '../../../shared/goto/index'
import { declarationItems, declarationRegexes, lspSymbolItems } from '../../../shared/goto/symbols'
import { normalizeFolder } from '../../../shared/folderKey'
import { toProjectPath } from '../../../shared/projectPaths'
import { api } from '../../api'
import { listCommands } from '../../commands/registry'
import { store } from '../../state'
import type { OutlineItem } from '../editorApi'
import { fileIndex, recentFiles } from '../fileIndex'

const MAX_REMOTE_SYMBOLS = 20_000
const MAX_RECENT = 8
const MIN_REMOTE_LETTERS = 2
const LSP_REQUEST_BASE = 2_000_000_000

interface Workspace {
  index: GotoIndex
  filesStale: boolean
  symbolsStale: boolean
  recents: GotoItem[]
}

const workspaces = new Map<string, Workspace>()
let watching = false
let lspRequest = LSP_REQUEST_BASE

function watch(): void {
  if (watching) return
  watching = true
  api.onFilesChanged((key) => {
    const known = workspaces.get(key)
    if (known) { known.filesStale = true; known.symbolsStale = true }
  })
}

export function workspaceFor(folder: string): Workspace {
  watch()
  const key = normalizeFolder(folder)
  let known = workspaces.get(key)
  if (!known) {
    known = { index: new GotoIndex(), filesStale: true, symbolsStale: false, recents: [] }
    workspaces.set(key, known)
  }
  return known
}

/** Files are listed once, then patched by what the file watcher reported: only paths that appeared or went away change the index. */
export async function syncFiles(folder: string): Promise<void> {
  const space = workspaceFor(folder)
  if (space.symbolsStale) {
    space.index.set('type', [])
    space.index.set('symbol', [])
    space.symbolsStale = false
  }
  if (!space.filesStale && space.index.size('file') > 0) return
  const listing = await fileIndex(folder)
  space.index.sync('file', fileItems(listing.files))
  space.filesStale = false
}

export function syncCommands(folder: string): void {
  const items: GotoItem[] = listCommands(store.state).map((command) => ({
    id: `command:${command.id}`, kind: 'command', name: command.title, detail: command.group ?? 'Actions', data: { id: command.id, shortcut: command.shortcut ?? '' }
  }))
  workspaceFor(folder).index.set('command', items)
}

export function recentItems(folder: string): GotoItem[] {
  const space = workspaceFor(folder)
  const stored = new Set(space.recents.map((item) => item.id))
  const files = fileItems(recentFiles(folder)).filter((item) => !stored.has(item.id))
  return [...space.recents, ...files].slice(0, MAX_RECENT)
}

export function noteRecent(folder: string, item: GotoItem): void {
  const space = workspaceFor(folder)
  space.recents = [item, ...space.recents.filter((known) => known.id !== item.id)].slice(0, MAX_RECENT)
}

export function outlineIndex(outline: readonly OutlineItem[]): GotoIndex {
  const index = new GotoIndex()
  index.add(outline.map((item, position) => ({
    id: `symbol:${position}`, kind: 'symbol', name: item.name, detail: `${item.kind} · line ${item.line}`, data: { line: item.line, column: 1 }
  })))
  return index
}

export interface RemoteContext {
  folder: string
  prefix: string
  anchor: string | null
}

let pendingLsp = 0

export function cancelRemote(): void {
  if (pendingLsp) api.lsp?.cancel(pendingLsp)
  pendingLsp = 0
}

async function fromLanguageServer(context: RemoteContext, text: string): Promise<GotoItem[]> {
  if (!api.lsp || !context.anchor || !lspLanguageFor(context.anchor)) return []
  cancelRemote()
  const requestId = ++lspRequest
  pendingLsp = requestId
  try {
    const reply = await api.lsp.request({ folder: context.folder, path: toProjectPath(context.prefix, context.anchor), method: 'workspace/symbol', params: { query: text }, requestId })
    return reply.ok ? lspSymbolItems(reply.result, context.folder, context.prefix) : []
  } catch {
    return []
  } finally {
    if (pendingLsp === requestId) pendingLsp = 0
  }
}

async function fromDeclarations(context: RemoteContext, text: string): Promise<GotoItem[]> {
  const found: GotoItem[] = []
  for (const query of declarationRegexes(text)) {
    const result = await api.searchFiles(context.folder, { query, matchCase: false, wholeWord: false, regex: true, include: '' }).catch(() => null)
    if (result?.ok) found.push(...declarationItems(result.files, context.prefix))
  }
  return found
}

/** Types and members the file list cannot know: asked of the language server and of a declaration search, then kept in the index for the next keystroke. */
export async function loadRemote(context: RemoteContext, text: string): Promise<boolean> {
  if ([...text].filter((char) => /\w/.test(char)).length < MIN_REMOTE_LETTERS) return false
  const space = workspaceFor(context.folder)
  if (space.index.size('type') + space.index.size('symbol') > MAX_REMOTE_SYMBOLS) return false
  const [language, declared] = await Promise.all([fromLanguageServer(context, text), fromDeclarations(context, text)])
  const items = [...declared, ...language]
  if (!items.length) return false
  space.index.add(items)
  return true
}

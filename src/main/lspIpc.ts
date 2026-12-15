import { ipcMain, type IpcMainEvent, type IpcMainInvokeEvent } from 'electron'
import { LSP_IPC, type LspWorkspaceTypescript } from '../shared/lspIpc'
import { LSP_MAX_MESSAGE_BYTES, type LspContentChange, type LspReply, type LspRequest } from '../shared/lsp'
import type { AreaIpcContext } from './areaContext'
import { lspService, setLspSink, workspaceTypescript } from './lsp/instance'

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null
const isInt = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value) && value >= 0
const isPath = (value: unknown): value is string => typeof value === 'string' && value.length > 0 && value.length < 4096 && !value.includes('\0') && !value.includes('\\')
const isPosition = (value: unknown): boolean => isRecord(value) && isInt(value.line) && isInt(value.character)
const isChange = (value: unknown): value is LspContentChange => isRecord(value) && typeof value.text === 'string' && value.text.length <= LSP_MAX_MESSAGE_BYTES * 8
  && (value.range === undefined || (isRecord(value.range) && isPosition(value.range.start) && isPosition(value.range.end)))

/** The language area's IPC: documents stay open in the language host, requests are cancellable and replies are size-capped. */
const KNOWN_MS = 5000

export function registerLspIpc(context: AreaIpcContext): void {
  const knownCache = new Map<string, { value: Promise<string | null>; at: number }>()
  const known = (folder: unknown): Promise<string | null> => {
    if (typeof folder !== 'string') return Promise.resolve(null)
    const cached = knownCache.get(folder)
    if (cached && Date.now() - cached.at < KNOWN_MS) return cached.value
    const value = context.known(folder)
    knownCache.set(folder, { value, at: Date.now() })
    if (knownCache.size > 50) knownCache.delete(knownCache.keys().next().value as string)
    return value
  }
  let order: Promise<unknown> = Promise.resolve()
  const ordered = <T>(task: () => Promise<T> | T): Promise<T> => {
    const run = order.then(task)
    order = run.catch(() => undefined)
    return run
  }
  setLspSink({
    diagnostics: (event) => { const win = context.window(); if (win && !win.isDestroyed()) win.webContents.send(LSP_IPC.diagnostics, event) },
    state: (event) => { const win = context.window(); if (win && !win.isDestroyed()) win.webContents.send(LSP_IPC.stateChanged, event) }
  })
  const owner = (event: IpcMainInvokeEvent | IpcMainEvent): boolean => {
    const win = context.window()
    return !!win && !win.isDestroyed() && event.sender === win.webContents && event.senderFrame === win.webContents.mainFrame
  }
  const refused: LspReply = { ok: false, error: 'Language access denied.' }

  ipcMain.handle(LSP_IPC.open, (event, request: unknown) => {
    if (!owner(event) || !isRecord(request) || !isPath(request.path) || !isInt(request.version) || typeof request.text !== 'string') return null
    const { path, version, text } = request as { path: string; version: number; text: string }
    return ordered(async () => {
      const folder = await known(request.folder)
      return folder ? lspService.open({ folder, path, version, text }) : null
    })
  })
  ipcMain.on(LSP_IPC.change, (event, request: unknown) => {
    if (!owner(event) || !isRecord(request) || !isPath(request.path) || !isInt(request.version) || !Array.isArray(request.changes) || request.changes.length > 5000 || !request.changes.every(isChange)) return
    const { path, version, changes } = request as { path: string; version: number; changes: LspContentChange[] }
    void ordered(async () => {
      const folder = await known(request.folder)
      if (folder) lspService.change({ folder, path, version, changes })
    })
  })
  ipcMain.on(LSP_IPC.close, (event, request: unknown) => {
    if (!owner(event) || !isRecord(request) || !isPath(request.path)) return
    const { path } = request as { path: string }
    void ordered(async () => {
      const folder = await known(request.folder)
      if (folder) lspService.close({ folder, path })
    })
  })
  ipcMain.handle(LSP_IPC.request, async (event, request: unknown): Promise<LspReply> => {
    if (!owner(event) || !isRecord(request) || !isPath(request.path) || typeof request.method !== 'string' || !isInt(request.requestId)) return refused
    const { path, method, requestId } = request as { path: string; method: string; requestId: number }
    await order
    const folder = await known(request.folder)
    return folder ? lspService.request({ folder, path, method, params: request.params, requestId } satisfies LspRequest) : refused
  })
  ipcMain.on(LSP_IPC.cancel, (event, requestId: unknown) => { if (owner(event) && isInt(requestId)) lspService.cancel(requestId) })
  ipcMain.handle(LSP_IPC.state, async (event, folder: unknown, path: unknown) => {
    if (!owner(event) || !isPath(path)) return null
    const root = await known(folder)
    return root ? lspService.state(root, path) : null
  })
  ipcMain.handle(LSP_IPC.restart, async (event, folder: unknown, path: unknown) => {
    if (!owner(event) || !isPath(path)) return null
    const root = await known(folder)
    return root ? lspService.restart(root, path) : null
  })
  ipcMain.handle(LSP_IPC.workspaceTypescript, async (event, folder: unknown, action: unknown): Promise<LspWorkspaceTypescript> => {
    const none: LspWorkspaceTypescript = { path: null, approved: false }
    const root = owner(event) && (action === 'status' || action === 'approve' || action === 'revoke') ? await known(folder) : null
    if (!root) return none
    if (action === 'approve') workspaceTypescript.approve(root)
    if (action === 'revoke') workspaceTypescript.revoke(root)
    const path = workspaceTypescript.candidate(root)
    return { path, approved: path !== null && workspaceTypescript.approved(root, path) }
  })
  ipcMain.handle(LSP_IPC.install, async (event) => {
    if (!owner(event)) return { ok: false, error: 'Language access denied.' }
    const { installCodeNav } = await import('./codeNav')
    return installCodeNav()
  })
}

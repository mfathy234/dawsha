import { ipcMain, type IpcMainEvent, type IpcMainInvokeEvent } from 'electron'
import { LSP_IPC } from '../shared/lspIpc'
import { LSP_MAX_MESSAGE_BYTES, type LspContentChange, type LspReply, type LspRequest } from '../shared/lsp'
import type { AreaIpcContext } from './areaContext'
import { lspService, setLspSink } from './lsp/instance'

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null
const isInt = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value) && value >= 0
const isPath = (value: unknown): value is string => typeof value === 'string' && value.length > 0 && value.length < 4096 && !value.includes('\0') && !value.includes('\\')
const isPosition = (value: unknown): boolean => isRecord(value) && isInt(value.line) && isInt(value.character)
const isChange = (value: unknown): value is LspContentChange => isRecord(value) && typeof value.text === 'string' && value.text.length <= LSP_MAX_MESSAGE_BYTES * 8
  && (value.range === undefined || (isRecord(value.range) && isPosition(value.range.start) && isPosition(value.range.end)))

/** The language area's IPC: documents stay open in the language host, requests are cancellable and replies are size-capped. */
export function registerLspIpc(context: AreaIpcContext): void {
  setLspSink({
    diagnostics: (event) => { const win = context.window(); if (win && !win.isDestroyed()) win.webContents.send(LSP_IPC.diagnostics, event) },
    state: (event) => { const win = context.window(); if (win && !win.isDestroyed()) win.webContents.send(LSP_IPC.stateChanged, event) }
  })
  const owner = (event: IpcMainInvokeEvent | IpcMainEvent): boolean => {
    const win = context.window()
    return !!win && !win.isDestroyed() && event.sender === win.webContents && event.senderFrame === win.webContents.mainFrame
  }
  const refused: LspReply = { ok: false, error: 'Language access denied.' }

  ipcMain.handle(LSP_IPC.open, async (event, request: unknown) => {
    if (!owner(event) || !isRecord(request) || !isPath(request.path) || !isInt(request.version) || typeof request.text !== 'string') return null
    const folder = await context.known(request.folder)
    return folder ? lspService.open({ folder, path: request.path, version: request.version, text: request.text }) : null
  })
  ipcMain.on(LSP_IPC.change, async (event, request: unknown) => {
    if (!owner(event) || !isRecord(request) || !isPath(request.path) || !isInt(request.version) || !Array.isArray(request.changes) || request.changes.length > 5000 || !request.changes.every(isChange)) return
    const folder = await context.known(request.folder)
    if (folder) lspService.change({ folder, path: request.path, version: request.version, changes: request.changes })
  })
  ipcMain.on(LSP_IPC.close, async (event, request: unknown) => {
    if (!owner(event) || !isRecord(request) || !isPath(request.path)) return
    const folder = await context.known(request.folder)
    if (folder) lspService.close({ folder, path: request.path })
  })
  ipcMain.handle(LSP_IPC.request, async (event, request: unknown): Promise<LspReply> => {
    if (!owner(event) || !isRecord(request) || !isPath(request.path) || typeof request.method !== 'string' || !isInt(request.requestId)) return refused
    const folder = await context.known(request.folder)
    return folder ? lspService.request({ folder, path: request.path, method: request.method, params: request.params, requestId: request.requestId } satisfies LspRequest) : refused
  })
  ipcMain.on(LSP_IPC.cancel, (event, requestId: unknown) => { if (owner(event) && isInt(requestId)) lspService.cancel(requestId) })
  ipcMain.handle(LSP_IPC.state, async (event, folder: unknown, path: unknown) => {
    const known = owner(event) && isPath(path) ? await context.known(folder) : null
    return known && isPath(path) ? lspService.state(known, path) : null
  })
  ipcMain.handle(LSP_IPC.restart, async (event, folder: unknown, path: unknown) => {
    const known = owner(event) && isPath(path) ? await context.known(folder) : null
    return known && isPath(path) ? lspService.restart(known, path) : null
  })
  ipcMain.handle(LSP_IPC.install, async (event) => {
    if (!owner(event)) return { ok: false, error: 'Language access denied.' }
    const { installCodeNav } = await import('./codeNav')
    return installCodeNav()
  })
}

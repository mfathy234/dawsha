import { ipcMain, shell, type BrowserWindow, type IpcMainInvokeEvent } from 'electron'
import { MCP_IPC, publicServer, type McpActionResult, type McpOpenResult, type McpReport, type McpRevealResult, type McpWriteResult } from '../shared/mcp'
import { parseDraft } from '../shared/mcpDraft'
import type { McpStatusReport } from '../shared/mcpStatus'
import { canWrite } from './mcpFiles'
import { claudeStatus } from './mcpStatus'
import { listMcpServers, mcpPaths, mcpServerFile, revealMcpValue, toggleMcpServer, type McpProject } from './mcpServers'
import { addMcpServer, editMcpServer, removeMcpServer, type WriteOutcome } from './mcpWrite'

interface McpStore {
  get(): { projects: ReadonlyArray<McpProject & { id: string }> }
}

const MAX_ID = 600
const BAD = 'That request was not valid.'
const isId = (value: unknown): value is string => typeof value === 'string' && value.length > 0 && value.length <= MAX_ID && !value.includes('\0')
const record = (value: unknown): Record<string, unknown> => (typeof value === 'object' && value !== null ? (value as Record<string, unknown>) : {})

function fromAppWindow(window: BrowserWindow | null, event: IpcMainInvokeEvent): boolean {
  return !!window && !window.isDestroyed() && event.sender === window.webContents && event.senderFrame === window.webContents.mainFrame
}

/** MCP page handlers. Requests name a listed server by id or carry a validated draft; they never carry a path, and only the agents' own config files are written. */
export function registerMcpIpc(getWindow: () => BrowserWindow | null, store: McpStore): void {
  const projects = (): McpProject[] => store.get().projects.map(({ id, name, folder }) => ({ id, name, folder }))
  const report = async (): Promise<McpReport> => {
    const paths = mcpPaths()
    const [servers, claude, codex, gemini] = await Promise.all([listMcpServers(paths, projects()), canWrite(paths.claudeJson), canWrite(paths.codexToml), canWrite(paths.geminiJson)])
    return { servers: servers.map(publicServer), projects: projects().map(({ id, name }) => ({ id: id as string, name })), writable: { claude, codex, gemini } }
  }
  const empty = (): McpReport => ({ servers: [], projects: [], writable: { claude: true, codex: true, gemini: true } })
  const handle = <R>(channel: string, refusal: R, run: (request: Record<string, unknown>) => Promise<R>): void => {
    ipcMain.handle(channel, (event, request: unknown) => (fromAppWindow(getWindow(), event) ? run(record(request)) : refusal))
  }
  const written = async (done: WriteOutcome): Promise<McpWriteResult> => (done.ok ? { ok: true, report: await report() } : done)

  ipcMain.handle(MCP_IPC.list, (event): Promise<McpReport> | McpReport => (fromAppWindow(getWindow(), event) ? report() : empty()))
  handle<McpActionResult>(MCP_IPC.toggle, { ok: false, error: BAD }, async ({ id, enabled }) => {
    if (!isId(id) || typeof enabled !== 'boolean') return { ok: false, error: BAD }
    const done = await toggleMcpServer(mcpPaths(), projects(), id, enabled)
    return done.ok ? { ok: true, report: await report() } : done
  })
  handle<McpRevealResult>(MCP_IPC.reveal, { ok: false, error: BAD }, async ({ id, key, group }) => {
    if (!isId(id) || typeof key !== 'string' || key.length > 300 || (group !== 'env' && group !== 'headers')) return { ok: false, error: BAD }
    const value = await revealMcpValue(mcpPaths(), projects(), id, key, group)
    return value === null ? { ok: false, error: 'That value could not be found.' } : { ok: true, value }
  })
  handle<McpOpenResult>(MCP_IPC.openFile, { ok: false, error: BAD }, async ({ id }) => {
    if (!isId(id)) return { ok: false, error: BAD }
    const file = await mcpServerFile(mcpPaths(), projects(), id)
    if (!file) return { ok: false, error: 'That server is no longer listed.' }
    const failed = await shell.openPath(file)
    return failed ? { ok: false, error: 'The file could not be opened.' } : { ok: true }
  })
  handle<McpWriteResult>(MCP_IPC.add, { ok: false, error: BAD }, async ({ draft }) => {
    const parsed = parseDraft(draft)
    return parsed ? written(await addMcpServer(mcpPaths(), projects(), parsed)) : { ok: false, error: BAD }
  })
  handle<McpWriteResult>(MCP_IPC.edit, { ok: false, error: BAD }, async ({ id, draft }) => {
    const parsed = parseDraft(draft)
    return isId(id) && parsed ? written(await editMcpServer(mcpPaths(), projects(), id, parsed)) : { ok: false, error: BAD }
  })
  handle<McpWriteResult>(MCP_IPC.remove, { ok: false, error: BAD }, async ({ id }) => (isId(id) ? written(await removeMcpServer(mcpPaths(), projects(), id)) : { ok: false, error: BAD }))
  handle<McpStatusReport>(MCP_IPC.status, { byId: {}, checkedAt: null, error: BAD }, async ({ force }) => {
    const list = await listMcpServers(mcpPaths(), projects())
    return claudeStatus(list, projects(), { force: force === true })
  })
}

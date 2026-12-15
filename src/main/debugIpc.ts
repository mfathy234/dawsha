import { testHook } from './testHooks'
import { onAreaShutdown } from './areaShutdown'
import { app, ipcMain, utilityProcess } from 'electron'
import { join } from 'node:path'
import { DEBUG_IPC } from '../shared/debugIpc'
import type { CustomConfigInput, DebugControl, DebugEvent, RunMode, SourceBreakpoint, ToolchainId } from '../shared/debug'
import type { AreaIpcContext } from './areaContext'
import { BreakpointStore } from './debug/breakpointStore'
import { isSafeTestFile } from './debug/testConfig'
import { configList, listConfigs, removeConfig, saveConfig } from './debug/configs'
import { createRunService } from './debug/runService'
import { SelectedStore } from './debug/selectedStore'
import { configHash, TrustStore } from './debug/trustStore'
import { createDebugSessions } from './debug/sessions'
import type { HostProcess } from './debug/hostClient'
import { devPorts } from './devPortsService'
import { createToolchain } from './toolchain'

const MODES: readonly RunMode[] = ['run', 'debug', 'hot']
const CONTROLS: readonly DebugControl[] = ['continue', 'pause', 'stepOver', 'stepInto', 'stepOut', 'restart', 'stop']
const TOOLS: readonly ToolchainId[] = ['sharpdbg', 'netcoredbg', 'js-debug', 'debugpy']

const str = (value: unknown, max = 4096): string => {
  if (typeof value !== 'string' || !value || value.length > max || value.includes('\0')) throw new Error('That request is not valid.')
  return value
}
const int = (value: unknown, min = 0, max = 2 ** 31 - 1): number => {
  if (typeof value !== 'number' || !Number.isInteger(value) || value < min || value > max) throw new Error('That request is not valid.')
  return value
}

function forkHost(): HostProcess {
  const child = utilityProcess.fork(join(__dirname, 'debugHost.js'), [], { serviceName: 'Dawsha Debugger', stdio: 'ignore' })
  return {
    postMessage: (message) => child.postMessage(message),
    onMessage: (listener) => { child.on('message', (message) => listener(message as never)) },
    onExit: (listener) => { child.once('exit', listener); child.once('error', listener) },
    kill: () => { child.kill() }
  }
}

const flag = (name: string): string | null => {
  const value = testHook(name)
  return value ? value : null
}

/** Run configurations, running apps, the debugger toolchain and debug sessions. Heavy parts start on first use. */
export function registerDebugIpc(context: AreaIpcContext): void {
  const dataDir = app.getPath('userData')
  const fakeDap = flag('DAWSHA_FAKE_DAP')
  const fixtures = join(__dirname, '..', '..', 'tests', 'fixtures')
  const fakeMissing = flag('DAWSHA_FAKE_TOOLCHAIN_MISSING')
  const send = (event: DebugEvent): void => {
    const win = context.window()
    if (win && !win.isDestroyed() && !win.webContents.isDestroyed()) win.webContents.send(DEBUG_IPC.event, event)
  }
  const toolchain = createToolchain({
    dir: testHook('DAWSHA_TOOLCHAIN_DIR') || join(dataDir, 'toolchain'),
    emit: send,
    fakeInstalled: !!fakeDap,
    fakeMissing: fakeMissing ? (fakeMissing === '1' ? join(fixtures, 'fakeToolchain', 'sharpdbg-fake.zip') : fakeMissing) : null
  })
  const store = new BreakpointStore(join(dataDir, 'debug-breakpoints.json'))
  const selected = new SelectedStore(join(dataDir, 'debug-selected.json'))
  const trust = new TrustStore(join(dataDir, 'debug-trust.json'))
  const sessions = createDebugSessions({ fork: forkHost, store })
  const runs = createRunService({
    emit: send,
    toolchain,
    trust,
    sessions: async () => sessions,
    breakpoints: (folder) => sessions.saved(folder),
    fakeAdapter: fakeDap ? (fakeDap === '1' ? join(fixtures, 'fakeDap', 'adapter.js') : fakeDap) : null,
    ports: {
      async owner(port) {
        const result = await devPorts.read(true)
        const found = result.ok ? result.ports.find((item) => item.port === port) : undefined
        return found ? { pid: found.pid, name: found.name, ...(found.startedAt ? { startedAt: new Date(found.startedAt).toISOString() } : {}) } : null
      },
      async stop(pid, port) {
        const result = await devPorts.read(true, true)
        const found = result.ok ? result.ports.find((item) => item.pid === pid && item.port === port) : undefined
        if (!found) return false
        return (await devPorts.stop(pid, port, found.startedAt)).ok
      }
    }
  })
  sessions.onEvent((event) => {
    runs.onSessionEvent(event)
    if (event.type !== 'output') send(event)
  })

  const owner = (event: Electron.IpcMainInvokeEvent): boolean => {
    const win = context.window()
    return !!win && !win.isDestroyed() && event.sender === win.webContents && event.senderFrame === win.webContents.mainFrame
  }
  const handle = (channel: string, fn: (...args: unknown[]) => unknown): void => {
    ipcMain.handle(channel, (event, ...args) => {
      if (!owner(event)) throw new Error('Debugging is only available in the application window.')
      return fn(...args)
    })
  }
  const folderOf = async (value: unknown): Promise<string> => {
    const known = await context.known(value)
    if (!known) throw new Error('This folder is not one of your projects.')
    return known
  }

  handle(DEBUG_IPC.configs, async (folder) => { const root = await folderOf(folder); return configList(root, await selected.get(root)) })
  handle(DEBUG_IPC.saveConfig, async (folder, input) => {
    const root = await folderOf(folder)
    if (!input || typeof input !== 'object') throw new Error('That request is not valid.')
    const id = await saveConfig(root, input as CustomConfigInput)
    const saved = (await listConfigs(root)).configs.find((config) => config.id === id)
    if (saved?.custom) await trust.set(root, id, configHash(saved))
    return configList(root, await selected.get(root))
  })
  handle(DEBUG_IPC.removeConfig, async (folder, id) => { const root = await folderOf(folder); await removeConfig(root, str(id, 512)); return configList(root, await selected.get(root)) })
  handle(DEBUG_IPC.selectConfig, async (folder, id) => selected.set(await folderOf(folder), str(id, 512)))
  handle(DEBUG_IPC.run, async (folder, configId, mode, options) => {
    if (!MODES.includes(mode as RunMode)) throw new Error('That request is not valid.')
    const raw = options && typeof options === 'object' ? (options as { port?: unknown; test?: unknown }) : {}
    const test = raw.test && typeof raw.test === 'object' ? (raw.test as { framework?: unknown; file?: unknown; name?: unknown }) : null
    if (test && test.framework !== 'vitest' && test.framework !== 'jest') throw new Error('That request is not valid.')
    if (test && (typeof test.file !== 'string' || !isSafeTestFile(test.file))) throw new Error('That request is not valid.')
    return runs.run(await folderOf(folder), str(configId, 512), mode as RunMode, {
      ...(raw.port === undefined ? {} : { port: int(raw.port, 1, 65535) }),
      ...(test ? { test: { framework: test.framework as 'vitest' | 'jest', file: str(test.file, 1024), name: str(test.name, 2048) } } : {})
    })
  })
  handle(DEBUG_IPC.stop, (id) => runs.stop(str(id, 100)))
  handle(DEBUG_IPC.stopAll, async (folder) => runs.stopAll(await folderOf(folder)))
  handle(DEBUG_IPC.restart, (id) => runs.restart(str(id, 100)))
  handle(DEBUG_IPC.apps, () => runs.list())
  handle(DEBUG_IPC.output, (id) => runs.output(str(id, 100)))
  handle(DEBUG_IPC.stopPortOwner, (pid, port) => runs.stopPortOwner(int(pid, 1), int(port, 1, 65535)))
  handle(DEBUG_IPC.trustConfig, async (folder, id, hash) => runs.trustConfig(await folderOf(folder), str(id, 512), str(hash, 64)))
  handle(DEBUG_IPC.fileSaved, async (folder, path) => runs.fileSaved(await folderOf(folder), str(path, 2048)))
  handle(DEBUG_IPC.toolchains, () => toolchain.all())
  const toolId = (value: unknown): ToolchainId => {
    const id = str(value, 40)
    if (!(TOOLS as readonly string[]).includes(id)) throw new Error('That request is not valid.')
    return id as ToolchainId
  }
  handle(DEBUG_IPC.installToolchain, (id) => toolchain.install(toolId(id)))
  handle(DEBUG_IPC.cancelInstall, (id) => toolchain.cancel(toolId(id)))
  handle(DEBUG_IPC.breakpoints, async (folder) => sessions.saved(await folderOf(folder)))
  handle(DEBUG_IPC.setBreakpoints, async (folder, file, items) => sessions.setBreakpoints(null, await folderOf(folder), str(file, 2048), items as SourceBreakpoint[]))
  handle(DEBUG_IPC.setExceptions, async (folder, ids) => {
    const root = await folderOf(folder)
    if (!Array.isArray(ids) || ids.some((id) => typeof id !== 'string')) throw new Error('That request is not valid.')
    const saved = await sessions.saved(root)
    await sessions.setExceptions(null, saved.exceptions.map((filter) => ({ ...filter, enabled: ids.includes(filter.id) })), root)
  })
  handle(DEBUG_IPC.control, (id, control) => {
    if (!CONTROLS.includes(control as DebugControl)) throw new Error('That request is not valid.')
    return sessions.control(str(id, 100), control as DebugControl)
  })
  handle(DEBUG_IPC.stack, (id, start) => sessions.stack(str(id, 100), int(start)))
  handle(DEBUG_IPC.scopes, (id, frame) => sessions.scopes(str(id, 100), int(frame)))
  handle(DEBUG_IPC.variables, (id, ref, start) => sessions.variables(str(id, 100), int(ref), int(start)))
  handle(DEBUG_IPC.evaluate, (id, frame, expression, context) =>
    sessions.evaluate(str(id, 100), frame === null ? null : int(frame), str(expression, 4096), context as 'watch' | 'repl' | 'hover'))

  onAreaShutdown('debugger', () => Promise.allSettled([runs.dispose(), sessions.dispose(), selected.flush(), trust.flush()]))
}

import { randomUUID } from 'node:crypto'
import { DEBUG_LIMITS, type DebugControl, type DebugEvent, type ExceptionFilter, type SavedBreakpoints, type SessionSnapshot, type SourceBreakpoint } from '../../shared/debug'
import { killRunTree } from '../runCommands/processes'
import type { BreakpointStore } from './breakpointStore'
import { createHostClient, type HostProcess } from './hostClient'
import type { HostReply } from './protocol'
import type { DebugLaunchRequest, DebugSessions } from './types'

/** Longer than the debug process needs to disconnect (3 s), give the adapter a moment (1.5 s) and kill its tree (1 s). */
const CLOSE_ALL_MS = 8000

export interface SessionsDeps {
  fork: () => HostProcess
  store: Pick<BreakpointStore, 'get' | 'setFile' | 'setExceptions' | 'flush'>
  idleMs?: number
  newId?: () => string
  kill?: (pid: number) => Promise<void>
}

const int = (value: unknown): value is number => Number.isInteger(value) && (value as number) >= 0
const text = (value: unknown, max = 4096): value is string => typeof value === 'string' && value.length > 0 && value.length <= max && !value.includes('\0')
const CONTROLS: readonly DebugControl[] = ['continue', 'pause', 'stepOver', 'stepInto', 'stepOut', 'restart', 'stop']
const CONTEXTS = ['watch', 'repl', 'hover']

function checkLaunch(request: DebugLaunchRequest): void {
  const adapter = request?.adapter
  if (!request || !text(request.folder) || !text(request.root) || !text(request.appId, 200) || !text(request.name, 500) || !adapter || !['stdio', 'tcp'].includes(adapter.transport) || typeof adapter.command !== 'string' || !Array.isArray(adapter.args) || !['launch', 'attach'].includes(request.request) || typeof request.args !== 'object' || !request.args)
    throw new Error('The debug configuration is not valid.')
}

function checkItems(items: unknown): asserts items is SourceBreakpoint[] {
  if (!Array.isArray(items) || items.length > 500 || items.some((item) => !item || !Number.isInteger(item.line) || item.line < 1 || typeof item.enabled !== 'boolean'))
    throw new Error('The breakpoints are not valid.')
}

/** The debug service main uses: validates, persists breakpoints, and forwards to the utility process. */
export function createDebugSessions({ fork, store, idleMs, newId = randomUUID, kill = killRunTree }: SessionsDeps): DebugSessions & {
  saved(folder: string): Promise<SavedBreakpoints>
  flush(): Promise<void>
  hostRunning(): boolean
} {
  const host = createHostClient(fork, idleMs)
  const folders = new Map<string, string>()
  const listeners = new Set<(event: DebugEvent) => void>()

  host.onEvent((event) => {
    if (event.type === 'session') {
      if (event.session.state === 'ended') folders.delete(event.session.id)
      else folders.set(event.session.id, event.session.folder)
    }
    for (const listener of [...listeners]) listener(event)
  })

  async function ask<T>(call: Promise<HostReply>): Promise<T> {
    const reply = await call
    if (!reply.ok) throw new Error(reply.error)
    return reply.data as T
  }

  const session = (id: unknown): string => {
    if (!text(id, 100)) throw new Error('Select a debug session.')
    return id
  }

  return {
    async start(request) {
      checkLaunch(request)
      const saved = await store.get(request.folder)
      const merged: DebugLaunchRequest = {
        ...request,
        breakpoints: Object.keys(request.breakpoints ?? {}).length ? request.breakpoints : saved.files,
        exceptions: request.exceptions?.length ? request.exceptions : saved.exceptions
      }
      const sessionId = newId()
      folders.set(sessionId, request.folder)
      try { return await ask<SessionSnapshot>(host.call({ op: 'start', sessionId, request: merged })) } catch (error) {
        folders.delete(sessionId)
        throw error
      }
    },
    async control(sessionId, control) {
      if (!CONTROLS.includes(control)) throw new Error('Unknown debug action.')
      await ask(host.call({ op: 'control', sessionId: session(sessionId), control }))
    },
    async setBreakpoints(sessionId, folder, file, items) {
      if (!text(folder) || !text(file, 2048)) throw new Error('The breakpoints are not valid.')
      checkItems(items)
      await store.setFile(folder, file, items)
      const live = sessionId ? folders.has(sessionId) : [...folders.values()].includes(folder)
      if (live && host.running) await ask(host.call({ op: 'setBreakpoints', sessionId: sessionId ? session(sessionId) : null, folder, file, items }))
    },
    async setExceptions(sessionId, filters: ExceptionFilter[], folder) {
      if (!Array.isArray(filters) || filters.some((filter) => !text(filter?.id, 100) || typeof filter.enabled !== 'boolean')) throw new Error('The exception settings are not valid.')
      if (folder) await store.setExceptions(folder, filters.filter((filter) => filter.enabled).map((filter) => filter.id))
      if (host.running && (sessionId ? folders.has(sessionId) : folders.size)) await ask(host.call({ op: 'setExceptions', sessionId: sessionId ? session(sessionId) : null, filters }))
    },
    stack(sessionId, start) {
      if (!int(start)) throw new Error('Choose where the stack starts.')
      return ask(host.call({ op: 'stack', sessionId: session(sessionId), start }))
    },
    scopes(sessionId, frameId) {
      if (!int(frameId)) throw new Error('Select a stack frame.')
      return ask(host.call({ op: 'scopes', sessionId: session(sessionId), frameId }))
    },
    variables(sessionId, ref, start) {
      if (!int(ref) || !int(start)) throw new Error('Select a variable.')
      return ask(host.call({ op: 'variables', sessionId: session(sessionId), ref, start }))
    },
    evaluate(sessionId, frameId, expression, context) {
      if (typeof expression !== 'string' || !expression.trim() || expression.length > DEBUG_LIMITS.valueBytes || !CONTEXTS.includes(context) || (frameId !== null && !int(frameId))) throw new Error('Type an expression to evaluate.')
      return ask(host.call({ op: 'evaluate', sessionId: session(sessionId), frameId, expression, context }))
    },
    onEvent(listener) {
      listeners.add(listener)
      return () => { listeners.delete(listener) }
    },
    saved: (folder) => store.get(folder),
    flush: () => store.flush(),
    hostRunning: () => host.running,
    async dispose() {
      if (host.running) await Promise.race([host.call({ op: 'closeAll' }), new Promise<void>((resolve) => setTimeout(resolve, CLOSE_ALL_MS).unref?.())])
      const survivors = host.adapterPids()
      host.dispose()
      await Promise.allSettled(survivors.map((pid) => kill(pid)))
      await store.flush()
    }
  }
}

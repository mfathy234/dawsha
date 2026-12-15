import { DEBUG_LIMITS, type DebugEvent, type OutputCategory } from '../../shared/debug'
import { DebugSession } from './dap/session'
import { openAdapter } from './dap/transport'
import type { HostMessage, HostReply, HostRequest } from './protocol'

export const OUTPUT_CHUNK_CHARS = 80_000

type Opener = typeof openAdapter

interface Chunk { category: OutputCategory; text: string }

/** Runs in the debug utility process: owns the adapters, batches their output and answers pulls. */
export function createHost(post: (message: HostMessage) => void, openAdapterProcess: Opener = openAdapter, batchMs: number = DEBUG_LIMITS.outputBatchMs) {
  const sessions = new Map<string, DebugSession>()
  const folders = new Map<string, string>()
  const pending = new Map<string, Chunk[]>()
  const seqs = new Map<string, number>()
  let timer: ReturnType<typeof setTimeout> | undefined

  function flush(): void {
    clearTimeout(timer)
    timer = undefined
    for (const [appId, chunks] of pending) {
      for (const chunk of chunks) {
        for (let at = 0; at < chunk.text.length; at += OUTPUT_CHUNK_CHARS) {
          const seq = (seqs.get(appId) ?? 0) + 1
          seqs.set(appId, seq)
          post({ push: true, event: { type: 'output', appId, category: chunk.category, text: chunk.text.slice(at, at + OUTPUT_CHUNK_CHARS), seq } })
        }
      }
    }
    pending.clear()
  }

  function output(appId: string, category: OutputCategory, text: string): void {
    const list = pending.get(appId) ?? []
    const last = list[list.length - 1]
    if (last?.category === category) last.text += text
    else list.push({ category, text })
    pending.set(appId, list)
    if (!timer) {
      timer = setTimeout(flush, batchMs)
      timer.unref?.()
    }
  }

  const emit = (event: DebugEvent): void => {
    if (event.type === 'session') flush()
    post({ push: true, event })
  }

  function session(id: string): DebugSession {
    const found = sessions.get(id)
    if (!found) throw new Error('That debug session has ended.')
    return found
  }

  const open: Opener = async (spec) => {
    const transport = await openAdapterProcess(spec)
    const { pid } = transport
    if (!pid) return transport
    post({ adapter: true, pid })
    const close = transport.close.bind(transport)
    transport.close = async () => {
      try { await close() } finally { post({ adapter: true, pid, gone: true }) }
    }
    return transport
  }

  async function run(request: HostRequest): Promise<unknown> {
    switch (request.op) {
      case 'start': {
        const created = new DebugSession(request.sessionId, request.request, {
          open,
          emit,
          output,
          done: (id) => { sessions.delete(id); folders.delete(id) }
        })
        sessions.set(request.sessionId, created)
        folders.set(request.sessionId, request.request.folder)
        return created.start()
      }
      case 'control': return session(request.sessionId).control(request.control)
      case 'setBreakpoints': {
        const targets = request.sessionId ? [session(request.sessionId)] : [...sessions].filter(([id]) => folders.get(id) === request.folder).map(([, found]) => found)
        await Promise.all(targets.map((target) => target.setBreakpoints(request.file, request.items)))
        return null
      }
      case 'setExceptions': {
        const targets = request.sessionId ? [session(request.sessionId)] : [...sessions.values()]
        await Promise.all(targets.map((target) => target.setExceptions(request.filters)))
        return null
      }
      case 'stack': return session(request.sessionId).stack(request.start)
      case 'scopes': return session(request.sessionId).scopes(request.frameId)
      case 'variables': return session(request.sessionId).variables(request.ref, request.start)
      case 'evaluate': return session(request.sessionId).evaluate(request.frameId, request.expression, request.context)
      case 'close': await sessions.get(request.sessionId)?.stop(); return null
      case 'closeAll': await Promise.all([...sessions.values()].map((entry) => entry.stop())); return null
    }
  }

  async function handle(request: HostRequest): Promise<HostReply> {
    try { return { id: request.id, ok: true, data: await run(request) } } catch (error) {
      return { id: request.id, ok: false, error: (error as Error).message }
    }
  }

  return { handle, flush, get size(): number { return sessions.size } }
}

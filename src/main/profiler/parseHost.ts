import { utilityProcess } from 'electron'
import { join } from 'node:path'
import type { FlameData } from '../../shared/speedscope'
import type { TraceParser } from './parseFile'

const PARSE_TIMEOUT_MS = 5 * 60 * 1000

/** Parses a trace in its own utility process, started for this one file and ended with it, so app start loads nothing of it. */
export function workerParser(script = join(__dirname, 'profilerParse.js')): TraceParser {
  return (file) => new Promise<FlameData>((resolve, reject) => {
    const child = utilityProcess.fork(script, [], { serviceName: 'Dawsha Trace Parser', stdio: 'ignore' })
    const finish = (settle: () => void): void => {
      clearTimeout(timer)
      child.kill()
      settle()
    }
    const timer = setTimeout(() => finish(() => reject(new Error('Reading the trace took too long.'))), PARSE_TIMEOUT_MS)
    child.on('message', (message: { ok: boolean; flame?: FlameData; error?: string }) => finish(() => (message.ok && message.flame ? resolve(message.flame) : reject(new Error(message.error ?? 'Could not read the trace.')))))
    child.on('exit', (code) => finish(() => reject(new Error(`The trace reader stopped (code ${code}).`))))
    child.postMessage({ file })
  })
}

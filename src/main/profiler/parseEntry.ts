import { parseTraceFile } from './parseFile'

/** Entry point of the trace-parser utility process: one request in, one capped call tree out. */
const parent = (process as unknown as { parentPort: { on(event: 'message', listener: (event: { data: { file: string } }) => void): void; postMessage(message: unknown): void } }).parentPort
parent.on('message', (event) => {
  parseTraceFile(event.data.file).then(
    (flame) => parent.postMessage({ ok: true, flame }),
    (error: Error) => parent.postMessage({ ok: false, error: error.message })
  )
})

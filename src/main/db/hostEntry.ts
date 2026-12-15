import { createHost } from './host'
import type { HostRequest } from './protocol'

/** Entry point of the database utility process. */
const parent = (process as unknown as { parentPort: { on(event: 'message', listener: (event: { data: HostRequest }) => void): void; postMessage(message: unknown): void } }).parentPort
const host = createHost()
parent.on('message', (event) => { void host.handle(event.data).then((reply) => parent.postMessage(reply)) })

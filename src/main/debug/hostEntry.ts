import { createHost } from './host'
import type { HostMessage, HostRequest } from './protocol'

/** Entry point of the debug utility process. */
const parent = (process as unknown as { parentPort: { on(event: 'message', listener: (event: { data: HostRequest }) => void): void; postMessage(message: unknown): void } }).parentPort
const post = (message: HostMessage): void => parent.postMessage(message)
const host = createHost(post)
parent.on('message', (event) => { void host.handle(event.data).then(post) })

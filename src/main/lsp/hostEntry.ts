import { createLspHost } from './host'
import { launchServer } from './launch'
import type { HostMessage, HostRequest } from './protocol'

/** Entry point of the language utility process. */
const parent = (process as unknown as { parentPort: { on(event: 'message', listener: (event: { data: HostRequest }) => void): void; postMessage(message: unknown): void } }).parentPort

const host = createLspHost({ launch: launchServer, emit: (message: HostMessage) => parent.postMessage(message) })
parent.on('message', (event) => { void host.handle(event.data).then((reply) => parent.postMessage(reply)) })

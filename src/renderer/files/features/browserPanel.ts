import { BrowserTab } from '../browserPane'
import { registerPanel } from '../panelRegistry'

registerPanel({ id: 'browser', order: 40, create: (host) => new BrowserTab({ send: host.send, sessions: host.sessions, sendElement: host.sendElement }) })

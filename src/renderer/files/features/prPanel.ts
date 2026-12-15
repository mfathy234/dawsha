import { PrPanel } from '../prPanel'
import { registerPanel } from '../panelRegistry'

registerPanel({ id: 'pr', order: 30, create: (host) => new PrPanel({ folder: host.folder, open: host.open, send: host.send }) })

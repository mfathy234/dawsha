import { ConfigPane } from '../configPane'
import { registerPanel } from '../panelRegistry'

registerPanel({ id: 'config', order: 10, create: (host) => new ConfigPane({ folder: host.folder, open: host.open }) })

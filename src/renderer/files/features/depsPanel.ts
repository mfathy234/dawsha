import { DepsPane } from '../depsPane'
import { registerPanel } from '../panelRegistry'

registerPanel({ id: 'deps', order: 20, create: (host) => new DepsPane({ folder: host.folder }) })

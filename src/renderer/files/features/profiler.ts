import { ProfilerPane } from '../profiler/profilerPane'
import { registerPanel } from '../panelRegistry'

registerPanel({ id: 'profiler', order: 60, create: (host) => new ProfilerPane(host) })

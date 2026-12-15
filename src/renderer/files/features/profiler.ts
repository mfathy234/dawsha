import { ProfilerPane } from '../profiler/profilerPane'
import { registerSideView } from '../sideViewRegistry'

registerSideView({ id: 'profiler', order: 50, create: (host) => new ProfilerPane(host) })

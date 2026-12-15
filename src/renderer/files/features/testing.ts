import { registerSideView } from '../sideViewRegistry'
import { TestsView } from '../testing/testsView'

registerSideView({ id: 'tests', order: 10, create: (host) => new TestsView(host) })

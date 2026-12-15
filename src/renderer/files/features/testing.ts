import { registerPanel } from '../panelRegistry'
import { registerSideView } from '../sideViewRegistry'
import { TestResultsPanel } from '../testing/testResultsPanel'
import { TestsView } from '../testing/testsView'

registerSideView({ id: 'tests', order: 10, create: (host) => new TestsView(host) })
registerPanel({ id: 'test-results', order: 15, create: (host) => new TestResultsPanel(host) })

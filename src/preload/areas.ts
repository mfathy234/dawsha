import { createLspPreload } from './lsp'
import { createDebugPreload } from './debug'
import { createTestingPreload } from './testing'
import { createLocalHistoryPreload } from './localHistory'
import { createProfilerPreload } from './profiler'
import { createWorkbenchPreload } from './workbench'
import { createExplorerPreload } from './explorer'
import type { AreaApi } from '../shared/areaIpc'

export function createAreaPreload(): AreaApi {
  return {
    lsp: createLspPreload(),
    debug: createDebugPreload(),
    testing: createTestingPreload(),
    localHistory: createLocalHistoryPreload(),
    profiler: createProfilerPreload(),
    workbench: createWorkbenchPreload(),
    explorer: createExplorerPreload()
  }
}

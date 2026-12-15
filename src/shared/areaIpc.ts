import { LSP_IPC, type LspApi } from './lspIpc'
import { DEBUG_IPC, type DebugApi } from './debugIpc'
import { TESTING_IPC, type TestingApi } from './testingIpc'
import { LOCAL_HISTORY_IPC, type LocalHistoryApi } from './localHistoryIpc'
import { PROFILER_IPC, type ProfilerApi } from './profilerIpc'
import { WORKBENCH_IPC, type WorkbenchApi } from './workbenchIpc'
import { EXPLORER_IPC, type ExplorerApi } from './explorerIpc'

export const AREA_IPC = {
  lsp: LSP_IPC,
  debug: DEBUG_IPC,
  testing: TESTING_IPC,
  localHistory: LOCAL_HISTORY_IPC,
  profiler: PROFILER_IPC,
  workbench: WORKBENCH_IPC,
  explorer: EXPLORER_IPC
} as const

export interface AreaApi {
  lsp: LspApi
  debug: DebugApi
  testing: TestingApi
  localHistory: LocalHistoryApi
  profiler: ProfilerApi
  workbench: WorkbenchApi,
  explorer: ExplorerApi
}

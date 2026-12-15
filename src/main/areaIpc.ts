import { registerLspIpc } from './lspIpc'
import { registerDebugIpc } from './debugIpc'
import { registerTestingIpc } from './testingIpc'
import { registerLocalHistoryIpc } from './localHistoryIpc'
import { registerProfilerIpc } from './profilerIpc'
import { registerWorkbenchIpc } from './workbenchIpc'
import type { AreaIpcContext } from './areaContext'

export const AREA_REGISTRARS = [
  registerLspIpc,
  registerDebugIpc,
  registerTestingIpc,
  registerLocalHistoryIpc,
  registerProfilerIpc,
  registerWorkbenchIpc
] as const

export function registerAreaIpc(context: AreaIpcContext): void {
  for (const register of AREA_REGISTRARS) register(context)
}

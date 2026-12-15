import type { GridApi } from '../../../shared/api'
import type { LspApi } from '../../../shared/lspIpc'

export const lspApi = (): LspApi => (window as unknown as { gridApi: GridApi }).gridApi.lsp

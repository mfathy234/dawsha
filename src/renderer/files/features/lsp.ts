import { registerPanel } from '../panelRegistry'
import { LspProblemsPane } from '../lsp/lspProblemsPane'
import { lspApi } from '../lsp/lspApi'
import { lspStore } from '../lsp/lspStore'
import { registerLspFolder } from '../lsp/lspWorkspace'

let attached = false

registerPanel({
  id: 'lsp',
  order: 5,
  create: (host) => {
    if (!attached) {
      attached = true
      lspStore.attach(lspApi())
    }
    const folder = host.folder()
    if (folder) registerLspFolder(folder)
    return new LspProblemsPane({ folder: host.folder, open: host.open }, lspStore, lspApi)
  }
})

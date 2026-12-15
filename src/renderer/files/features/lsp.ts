import { registerPanel } from '../panelRegistry'
import { LspProblemsPane } from '../lsp/lspProblemsPane'
import { lspApi } from '../lsp/lspApi'
import { lspStore } from '../lsp/lspStore'
import { toRepoPath } from '../../../shared/projectPaths'
import { lspPrefixOf, registerLspFolder } from '../lsp/lspWorkspace'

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
    return new LspProblemsPane({ folder: host.folder, open: (path, line) => host.open(toRepoPath(lspPrefixOf(host.folder() ?? ''), path), line) }, lspStore, lspApi)
  }
})

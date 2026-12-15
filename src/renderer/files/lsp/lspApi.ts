import type { GridApi } from '../../../shared/api'
import type { LspApi } from '../../../shared/lspIpc'
import { toProjectPath, toRepoPath } from '../../../shared/projectPaths'
import { lspPrefixOf } from './lspWorkspace'

const wrapped = new WeakMap<LspApi, LspApi>()

/** The language API with project-relative paths, as the models and the store use them. The host resolves repository-relative paths, so this is the one place they are converted, in both directions. */
export function projectPathLspApi(raw: LspApi): LspApi {
  const toRepo = (folder: string, path: string): string => toRepoPath(lspPrefixOf(folder), path)
  return {
    open: (request) => raw.open({ ...request, path: toRepo(request.folder, request.path) }),
    change: (request) => raw.change({ ...request, path: toRepo(request.folder, request.path) }),
    close: (request) => raw.close({ ...request, path: toRepo(request.folder, request.path) }),
    request: (request) => raw.request({ ...request, path: toRepo(request.folder, request.path) }),
    cancel: (requestId) => raw.cancel(requestId),
    state: (folder, path) => raw.state(folder, toRepo(folder, path)),
    restart: (folder, path) => raw.restart(folder, toRepo(folder, path)),
    install: () => raw.install(),
    workspaceTypescript: (folder, action) => raw.workspaceTypescript(folder, action),
    onDiagnostics: (listener) => raw.onDiagnostics((event) => listener({ ...event, path: toProjectPath(lspPrefixOf(event.folder), event.path) })),
    onState: (listener) => raw.onState(listener)
  }
}

export const lspApi = (): LspApi => {
  const raw = (window as unknown as { gridApi: GridApi }).gridApi.lsp
  let api = wrapped.get(raw)
  if (!api) {
    api = projectPathLspApi(raw)
    wrapped.set(raw, api)
  }
  return api
}

import { beforeEach, describe, expect, it, vi } from 'vitest'
import { projectPathLspApi } from '../../src/renderer/files/lsp/lspApi'
import { registerLspFolder, resetLspFolders } from '../../src/renderer/files/lsp/lspWorkspace'
import type { LspApi } from '../../src/shared/lspIpc'

function rawApi() {
  let diagnostics: (event: { folder: string; path: string; diagnostics: never[] }) => void = () => undefined
  const api = {
    open: vi.fn(async () => null), change: vi.fn(), close: vi.fn(), cancel: vi.fn(),
    request: vi.fn(async () => ({ ok: true as const, result: null })),
    state: vi.fn(async () => null), restart: vi.fn(async () => null), install: vi.fn(), workspaceTypescript: vi.fn(),
    onDiagnostics: vi.fn((listener: typeof diagnostics) => { diagnostics = listener; return () => undefined }), onState: vi.fn(() => () => undefined)
  }
  return { api: api as unknown as LspApi & typeof api, emit: (path: string) => diagnostics({ folder: '/repo/packages/web', path, diagnostics: [] }) }
}

describe('language host paths in a project below the repository root', () => {
  beforeEach(() => resetLspFolders())

  it('sends repository-relative paths and hands back project-relative ones', () => {
    registerLspFolder('/repo/packages/web', 'packages/web')
    const { api, emit } = rawApi()
    const wrapped = projectPathLspApi(api)
    const folder = '/repo/packages/web'
    void wrapped.open({ folder, path: 'src/a.ts', version: 1, text: '' })
    wrapped.change({ folder, path: 'src/a.ts', version: 2, changes: [] })
    wrapped.close({ folder, path: 'src/a.ts' })
    void wrapped.request({ folder, path: 'src/a.ts', method: 'm', params: {}, requestId: 1 })
    void wrapped.state(folder, 'src/a.ts')
    void wrapped.restart(folder, 'src/a.ts')
    for (const call of [api.open, api.change, api.close, api.request]) expect((call.mock.calls[0] as unknown[])[0]).toMatchObject({ path: 'packages/web/src/a.ts' })
    expect(api.state).toHaveBeenCalledWith(folder, 'packages/web/src/a.ts')
    expect(api.restart).toHaveBeenCalledWith(folder, 'packages/web/src/a.ts')

    const seen: string[] = []
    wrapped.onDiagnostics((event) => seen.push(event.path))
    emit('packages/web/src/a.ts')
    expect(seen).toEqual(['src/a.ts'])
  })

  it('leaves paths alone for a project at the repository root', () => {
    registerLspFolder('/repo/packages/web', '')
    const { api } = rawApi()
    void projectPathLspApi(api).open({ folder: '/repo/packages/web', path: 'src/a.ts', version: 1, text: '' })
    expect((api.open.mock.calls[0] as unknown[])[0]).toMatchObject({ path: 'src/a.ts' })
  })
})

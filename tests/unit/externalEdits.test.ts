import { beforeEach, describe, expect, it, vi } from 'vitest'

const projectFile = vi.fn()
const writeProjectFile = vi.fn()
const toast = vi.fn()
vi.mock('../../src/renderer/api', () => ({ api: { projectFile, writeProjectFile } }))
vi.mock('../../src/renderer/components/toast', () => ({ toast }))

const { applyExternalEdits, externalTarget } = await import('../../src/renderer/files/monaco/externalEdits')
const { registerLspFolder, resetLspFolders } = await import('../../src/renderer/files/lsp/lspWorkspace')

const edit = (uri: string) => ({ uri, edits: [{ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 0 } }, newText: 'x' }] })

beforeEach(() => {
  resetLspFolders()
  projectFile.mockReset().mockResolvedValue({ ok: true, text: 'a', truncated: false, mtimeMs: 1 })
  writeProjectFile.mockReset().mockResolvedValue({ ok: true })
  toast.mockReset()
})

describe('externalTarget', () => {
  it('accepts file URIs inside the folder and rejects other schemes, hosts, traversal and other folders', () => {
    expect(externalTarget('file:///proj/src/a.ts', '/proj')).toEqual({ folder: '/proj', path: 'src/a.ts' })
    expect(externalTarget('https://proj/src/a.ts', '/proj')).toBeNull()
    expect(externalTarget('file://server/proj/src/a.ts', '/proj')).toBeNull()
    expect(externalTarget('file:///proj/../other/a.ts', '/proj')).toBeNull()
    expect(externalTarget('file:///proj/%2e%2e/other/a.ts', '/proj')).toBeNull()
    expect(externalTarget('file:///other/a.ts', '/proj')).toBeNull()
  })
})

describe('applyExternalEdits', () => {
  it('never writes to a project other than the one that asked, even when that project is registered', async () => {
    registerLspFolder('/proj')
    registerLspFolder('/other')
    const applied = await applyExternalEdits([edit('file:///proj/a.ts'), edit('file:///other/b.ts')], '/proj')
    expect(applied).toBe(false)
    expect(writeProjectFile).not.toHaveBeenCalled()
    expect(toast).toHaveBeenCalled()
  })

  it('writes every file once all of them are checked', async () => {
    registerLspFolder('/proj')
    const applied = await applyExternalEdits([edit('file:///proj/a.ts'), edit('file:///proj/b.ts')], '/proj')
    expect(applied).toBe(true)
    expect(writeProjectFile).toHaveBeenCalledTimes(2)
    expect(writeProjectFile).toHaveBeenCalledWith('/proj', 'a.ts', 'xa', 1)
  })

  it('writes nothing when one file cannot be read', async () => {
    registerLspFolder('/proj')
    projectFile.mockResolvedValueOnce({ ok: true, text: 'a', truncated: false, mtimeMs: 1 }).mockResolvedValueOnce({ ok: false })
    expect(await applyExternalEdits([edit('file:///proj/a.ts'), edit('file:///proj/b.ts')], '/proj')).toBe(false)
    expect(writeProjectFile).not.toHaveBeenCalled()
  })
})

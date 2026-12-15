import { describe, expect, it, vi } from 'vitest'
import { resolveLspFile } from '../../src/renderer/files/lsp/lspWorkspace'
import { LspStore } from '../../src/renderer/files/lsp/lspStore'
import { buildRows, visibleWindow } from '../../src/renderer/files/lsp/lspRows'
import { noticeFor, serverLabel } from '../../src/renderer/files/lsp/lspNotice'
import type { LspApi } from '../../src/shared/lspIpc'
import type { LspDiagnostic } from '../../src/shared/lsp'

const at = (line: number): LspDiagnostic['range'] => ({ start: { line, character: 2 }, end: { line, character: 5 } })

describe('workspace folder matching', () => {
  it('picks the longest folder and returns a forward-slash relative path', () => {
    expect(resolveLspFile('/work/app/src/a.ts', ['/work', '/work/app'])).toEqual({ folder: '/work/app', path: 'src/a.ts' })
    expect(resolveLspFile('/work/other/a.ts', ['/work/app'])).toBeNull()
    expect(resolveLspFile('/work/application/a.ts', ['/work/app'])).toBeNull()
  })

  it('matches Windows paths whatever the drive letter case and separator', () => {
    expect(resolveLspFile('c:\\Proj\\src\\a.cs', ['C:/proj'])).toEqual({ folder: 'C:/proj', path: 'src/a.cs' })
    expect(resolveLspFile('/c:/proj/a.cs', ['C:\\proj\\'])).toEqual({ folder: 'C:\\proj\\', path: 'a.cs' })
  })
})

describe('LspStore', () => {
  it('keeps diagnostics per file, counts them and drops a file when it clears', () => {
    const store = new LspStore()
    const seen = vi.fn()
    store.subscribe(seen)
    store.setDiagnostics({ folder: '/p', path: 'a.ts', diagnostics: [{ range: at(0), severity: 1, message: 'e' }, { range: at(1), severity: 2, message: 'w' }, { range: at(2), severity: 3, message: 'i' }] })
    store.setDiagnostics({ folder: '/q', path: 'a.ts', diagnostics: [{ range: at(0), message: 'other' }] })
    expect(store.counts('/p')).toEqual({ errors: 1, warnings: 1, infos: 1 })
    expect(store.filesIn('/p')).toHaveLength(1)
    store.setDiagnostics({ folder: '/p', path: 'a.ts', diagnostics: [] })
    store.setDiagnostics({ folder: '/p', path: 'a.ts', diagnostics: [] })
    expect(store.filesIn('/p')).toEqual([])
    expect(seen).toHaveBeenCalledTimes(3)
  })

  it('follows the host events and stops when detached', () => {
    const handlers: { d?: (e: never) => void; s?: (e: never) => void } = {}
    const api = { onDiagnostics: (cb: never) => { handlers.d = cb; return () => { handlers.d = undefined } }, onState: (cb: never) => { handlers.s = cb; return () => { handlers.s = undefined } } } as unknown as LspApi
    const store = new LspStore()
    store.attach(api)
    handlers.s?.({ folder: '/p', language: 'csharp', state: 'loading', message: 'Loading Shop.sln: 14 of 31 projects' } as never)
    expect(store.stateOf('/p', 'csharp')?.state).toBe('loading')
    store.noteOpen('/p', 'csharp', 'src/A.cs')
    expect(store.pathFor('/p', 'csharp')).toBe('src/A.cs')
    store.dispose()
    expect(handlers.d).toBeUndefined()
  })
})

describe('rows', () => {
  const files = [
    { folder: '/p', path: 'a.ts', diagnostics: [{ range: at(5), severity: 2 as const, message: 'later' }, { range: at(1), severity: 1 as const, message: 'first', source: 'ts', code: 2304 }] },
    { folder: '/p', path: 'b.ts', diagnostics: [{ range: at(0), severity: 2 as const, message: 'warn' }] }
  ]

  it('groups by file and orders by position', () => {
    const rows = buildRows(files, 'all')
    expect(rows.map((row) => row.kind)).toEqual(['file', 'problem', 'problem', 'file', 'problem'])
    expect(rows[1]).toMatchObject({ line: 2, column: 3, severity: 'error', source: 'ts 2304' })
  })

  it('filters by severity and omits files left empty', () => {
    const rows = buildRows(files, 'error')
    expect(rows).toHaveLength(2)
    expect(buildRows(files, 'warning').filter((row) => row.kind === 'file')).toHaveLength(2)
  })

  it('windows large lists', () => {
    expect(visibleWindow(10_000, 30, 3000, 300, 5)).toEqual({ start: 95, end: 115 })
    expect(visibleWindow(3, 30, 0, 500)).toEqual({ start: 0, end: 3 })
  })
})

describe('server notices', () => {
  it('describes a missing server and offers install only when it can', () => {
    expect(noticeFor({ language: 'csharp', state: 'missing', canInstall: true })).toMatchObject({ kind: 'missing', title: 'No language server for C#', actions: ['install'] })
    expect(noticeFor({ language: 'csharp', state: 'missing' })?.actions).toEqual([])
  })

  it('describes loading and stopped servers and stays quiet when ready', () => {
    expect(noticeFor({ language: 'csharp', state: 'loading', message: 'Loading Shop.sln: 14 of 31 projects' })).toMatchObject({ kind: 'loading', title: 'Loading the solution' })
    expect(noticeFor({ language: 'python', state: 'stopped' })).toMatchObject({ kind: 'stopped', actions: ['restart'] })
    expect(noticeFor({ language: 'python', state: 'ready' })).toBeNull()
    expect(noticeFor(undefined)).toBeNull()
    expect(serverLabel({ language: 'csharp', state: 'missing' })).toBe('No language server')
  })
})

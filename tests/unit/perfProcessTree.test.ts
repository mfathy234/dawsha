import { describe, expect, it } from 'vitest'
import { descendants, parseCimJson, treeTotal, type ProcessRow } from '../perf/baseline/processTree'

const rows: ProcessRow[] = [
  { pid: 1, ppid: 0, name: 'explorer.exe', privateBytes: 999 },
  { pid: 10, ppid: 1, name: 'Dawsha.exe', privateBytes: 100 },
  { pid: 11, ppid: 10, name: 'Dawsha.exe', privateBytes: 50 },
  { pid: 12, ppid: 10, name: 'pwsh.exe', privateBytes: 30 },
  { pid: 13, ppid: 12, name: 'node.exe', privateBytes: 20 },
  { pid: 20, ppid: 1, name: 'other.exe', privateBytes: 7 }
]

describe('descendants', () => {
  it('returns the root and every descendant, root first', () => {
    const found = descendants(rows, 10)
    expect(found[0].pid).toBe(10)
    expect(found.map((r) => r.pid).sort((a, b) => a - b)).toEqual([10, 11, 12, 13])
  })
  it('returns empty when the root is missing', () => {
    expect(descendants(rows, 404)).toEqual([])
  })
  it('survives pid reuse cycles', () => {
    const cyclic: ProcessRow[] = [
      { pid: 5, ppid: 6, name: 'a', privateBytes: 1 },
      { pid: 6, ppid: 5, name: 'b', privateBytes: 2 }
    ]
    expect(descendants(cyclic, 5).map((r) => r.pid).sort()).toEqual([5, 6])
  })
})

describe('treeTotal', () => {
  it('sums private bytes and groups by name', () => {
    expect(treeTotal(rows, 10)).toEqual({ total: 200, count: 4, byName: { 'Dawsha.exe': 150, 'pwsh.exe': 30, 'node.exe': 20 } })
  })
  it('is zero for a missing root', () => {
    expect(treeTotal(rows, 404)).toEqual({ total: 0, count: 0, byName: {} })
  })
})

describe('parseCimJson', () => {
  it('reads the ConvertTo-Json array shape', () => {
    const text = JSON.stringify([
      { ProcessId: 10, ParentProcessId: 1, Name: 'Dawsha.exe', PrivatePageCount: 4096 },
      { ProcessId: 11, ParentProcessId: 10, Name: 'pwsh.exe', PrivatePageCount: '8192' }
    ])
    expect(parseCimJson(text)).toEqual([
      { pid: 10, ppid: 1, name: 'Dawsha.exe', privateBytes: 4096 },
      { pid: 11, ppid: 10, name: 'pwsh.exe', privateBytes: 8192 }
    ])
  })
  it('accepts a single object and skips rows without ids', () => {
    expect(parseCimJson(JSON.stringify({ ProcessId: 3, ParentProcessId: 0, Name: 'x', PrivatePageCount: null }))).toEqual([{ pid: 3, ppid: 0, name: 'x', privateBytes: 0 }])
    expect(parseCimJson(JSON.stringify([{ Name: 'ghost' }]))).toEqual([])
  })
  it('treats blank output as no processes and throws on bad JSON', () => {
    expect(parseCimJson('  \n')).toEqual([])
    expect(() => parseCimJson('{nope')).toThrow(SyntaxError)
  })
})

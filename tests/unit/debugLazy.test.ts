import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'

const read = (rel: string): string => readFileSync(join(__dirname, '../../src/renderer/files', rel), 'utf8')
const staticImports = (source: string): string[] => [...source.matchAll(/^import(?:[^'"]*from)?\s*['"]([^'"]+)['"]/gm)].map((match) => match[1])

describe('debug feature stays light at app start', () => {
  it('loads the Run & Debug view and the configuration dialog only on first use', () => {
    for (const file of ['features/debug.ts', 'debug/attach.ts', 'debug/runBar.ts', 'debug/commands.ts', 'debug/runPanel.ts', 'debug/editorBridge.ts']) {
      const heavy = staticImports(read(file)).filter((path) => /debugView|configDialog|variablesTree/.test(path))
      expect(heavy, file).toEqual([])
    }
    expect(read('features/debug.ts')).toContain("import('../debug/debugView')")
    expect(read('debug/runBar.ts')).toContain("import('./configDialog')")
  })

  it('has no interval timers', () => {
    for (const file of ['debug/runBar.ts', 'debug/store.ts', 'debug/debugView.ts', 'debug/runPanel.ts']) expect(read(file), file).not.toMatch(/setInterval/)
  })

  it('does not keep preferences in localStorage', () => {
    for (const file of ['debug/runBar.ts', 'debug/store.ts', 'debug/debugView.ts']) expect(read(file), file).not.toMatch(/localStorage/)
  })
})

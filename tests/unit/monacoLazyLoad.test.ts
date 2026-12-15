import { existsSync, readFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { describe, expect, it } from 'vitest'

const STATIC_IMPORT = /^(?:import|export)(?!\s+type)[^'"\n]*?(?:from\s+)?['"]([^'"]+)['"]/gm

function resolveSource(from: string, specifier: string): string | null {
  if (!specifier.startsWith('.')) return null
  const base = resolve(dirname(from), specifier)
  for (const candidate of [base, `${base}.ts`, join(base, 'index.ts')]) if (existsSync(candidate) && candidate.endsWith('.ts')) return candidate
  return null
}

/** Every renderer source file reachable from the entry through static imports only. */
function reachable(entry: string): { files: Set<string>; packages: Set<string> } {
  const files = new Set<string>()
  const packages = new Set<string>()
  const queue = [resolve(entry)]
  while (queue.length > 0) {
    const file = queue.pop() as string
    if (files.has(file)) continue
    files.add(file)
    const text = readFileSync(file, 'utf8')
    for (const match of text.matchAll(STATIC_IMPORT)) {
      const next = resolveSource(file, match[1])
      if (next) queue.push(next)
      else if (!match[1].startsWith('.')) packages.add(match[1])
    }
  }
  return { files, packages }
}

describe('Monaco stays out of app start', () => {
  const graph = reachable('src/renderer/main.ts')
  const normal = (path: string): string => path.replace(/\\/g, '/')

  it('nothing the page loads at start imports monaco-editor', () => {
    expect(graph.files.size).toBeGreaterThan(50)
    expect([...graph.packages].filter((name) => name.includes('monaco-editor'))).toEqual([])
    expect([...graph.files].map(normal).filter((path) => path.includes('/node_modules/monaco-editor/'))).toEqual([])
  })

  it('no Monaco implementation file is reachable statically, so opening Files does not load it', () => {
    expect([...graph.files].map(normal).filter((path) => path.includes('/files/monaco/'))).toEqual([])
  })

  it('the loader imports the runtime on demand, inside the function that needs it', () => {
    const loader = readFileSync('src/renderer/files/monaco/loader.ts', 'utf8')
    expect(loader).toContain("import('./runtime')")
    expect(loader).not.toMatch(/^import(?!\s+type)[^\n]*['"]\.\/runtime['"]/m)
    const picker = readFileSync('src/renderer/files/editorLoader.ts', 'utf8')
    expect(picker).toContain("import('./monaco/module')")
  })

  it('the worker is a file in the build, never a blob the CSP would refuse', () => {
    const runtime = readFileSync('src/renderer/files/monaco/runtime.ts', 'utf8')
    expect(runtime).toContain("new URL('./editorWorker.ts', import.meta.url)")
    expect(runtime).not.toContain('Blob')
  })
})

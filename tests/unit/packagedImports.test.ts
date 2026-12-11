import { existsSync, readFileSync, statSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { describe, expect, it } from 'vitest'

// The installer leaves out node_modules packages that only the renderer uses (vite bundles them
// into out/renderer). The main process and the preloads load their packages from the installed
// app at runtime, so importing one of those packages there starts in development but crashes
// the installed app with "Cannot find module".
const root = resolve(__dirname, '../..')

function excludedPackagePatterns(): RegExp[] {
  const config = readFileSync(join(root, 'electron-builder.yml'), 'utf8')
  const patterns: RegExp[] = []
  for (const match of config.matchAll(/^\s*-\s*'!node_modules\/([^']+)\/\*\*'/gm)) {
    const glob = match[1]
    if (glob.includes('**')) continue // file-type filters such as **/*.md, not whole packages
    const braces = /^(.*?)\{([^}]+)\}(.*)$/.exec(glob)
    const names = braces ? braces[2].split(',').map(part => `${braces[1]}${part}${braces[3]}`) : [glob]
    for (const name of names) {
      // '@codemirror' covers every '@codemirror/...' package; 'node-pty/src' is a folder, not a package.
      if (name.includes('/') && !name.startsWith('@')) continue
      const escaped = name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
      patterns.push(new RegExp(`^${escaped}(/|$)`))
    }
  }
  return patterns
}

// Runtime imports only: 'import type' and 'export type' are erased by the build.
const IMPORT = /(?:^|[\n;])\s*(?:import|export)\s+(?!type\s)[^'";]*?from\s*['"]([^'"]+)['"]|(?:^|[\n;])\s*import\s*['"]([^'"]+)['"]|\b(?:import|require)\s*\(\s*['"]([^'"]+)['"]\s*\)/g

function resolveLocal(from: string, specifier: string): string | null {
  const base = resolve(dirname(from), specifier)
  for (const candidate of [base, `${base}.ts`, `${base}.mts`, join(base, 'index.ts'), base.replace(/\.js$/, '.ts')]) {
    if (existsSync(candidate) && statSync(candidate).isFile()) return candidate
  }
  return null
}

/** Every package the bundle reached from these entry points imports at runtime, with the file that imports it. */
function runtimePackages(entries: string[]): { file: string; specifier: string }[] {
  const seen = new Set<string>()
  const queue = entries.map(entry => join(root, entry))
  const found: { file: string; specifier: string }[] = []
  while (queue.length) {
    const file = queue.pop()!
    if (seen.has(file)) continue
    seen.add(file)
    const source = readFileSync(file, 'utf8').replace(/\/\*[\s\S]*?\*\//g, '').replace(/^\s*\/\/.*$/gm, '')
    for (const match of source.matchAll(IMPORT)) {
      const specifier = match[1] ?? match[2] ?? match[3]
      if (specifier.startsWith('.')) {
        const local = resolveLocal(file, specifier)
        if (local) queue.push(local)
      } else if (!specifier.startsWith('node:')) found.push({ file: file.slice(root.length + 1), specifier })
    }
  }
  return found
}

describe('packaged runtime imports', () => {
  const excluded = excludedPackagePatterns()

  it('reads the excluded packages from electron-builder.yml', () => {
    expect(excluded.some(pattern => pattern.test('@codemirror/merge'))).toBe(true)
    expect(excluded.some(pattern => pattern.test('@xterm/xterm'))).toBe(true)
    expect(excluded.some(pattern => pattern.test('node-pty'))).toBe(false)
  })

  it('the main process and the preloads import no package that the installer leaves out', () => {
    const offenders = runtimePackages(['src/main/index.ts', 'src/preload/index.ts', 'src/preload/mini.ts'])
      .filter(({ specifier }) => excluded.some(pattern => pattern.test(specifier)))
      .map(({ file, specifier }) => `${file} -> ${specifier}`)
    expect(offenders).toEqual([])
  })
})

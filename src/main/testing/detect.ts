import { readdir, readFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { TestFramework } from '../../shared/testingIpc'

const SKIP = new Set(['node_modules', '.git', 'bin', 'obj', 'dist', 'out', 'build', '.venv', 'venv', '__pycache__', '.next', 'coverage', 'artifacts', '.dawsha'])
const MAX_ENTRIES = 6000
const MAX_DEPTH = 6

export interface Detection {
  frameworks: TestFramework[]
  dotnetTargets: string[]
  scriptFramework: 'vitest' | 'jest' | null
  /** Project-relative files per language, for locating and scanning tests. */
  csFiles: string[]
  csprojs: string[]
  pyFiles: string[]
}

async function walk(root: string): Promise<{ files: string[]; truncated: boolean }> {
  const files: string[] = []
  const queue: Array<{ dir: string; depth: number }> = [{ dir: '', depth: 0 }]
  let truncated = false
  while (queue.length) {
    const { dir, depth } = queue.shift()!
    const entries = await readdir(join(root, dir), { withFileTypes: true }).catch(() => [])
    for (const entry of entries) {
      if (files.length >= MAX_ENTRIES) { truncated = true; break }
      const rel = dir ? `${dir}/${entry.name}` : entry.name
      if (entry.isDirectory()) {
        if (!SKIP.has(entry.name) && depth < MAX_DEPTH) queue.push({ dir: rel, depth: depth + 1 })
      } else if (entry.isFile()) files.push(rel)
    }
    await new Promise<void>((resolve) => setImmediate(resolve))
  }
  return { files, truncated }
}

export async function detectTests(folder: string): Promise<Detection & { truncated: boolean }> {
  const { files, truncated } = await walk(folder)
  const csprojs: string[] = []
  for (const file of files.filter((f) => /\.csproj$/i.test(f)).slice(0, 80)) {
    const text = await readFile(join(folder, file), 'utf8').catch(() => '')
    if (/Microsoft\.NET\.Test\.Sdk|xunit|nunit|MSTest/i.test(text)) csprojs.push(file)
  }
  const solution = files.find((f) => !f.includes('/') && /\.(sln|slnx)$/i.test(f))
  const dotnetTargets = csprojs.length ? (solution ? [solution] : csprojs) : []
  let scriptFramework: Detection['scriptFramework'] = null
  const pkg = await readFile(join(folder, 'package.json'), 'utf8').then((text) => JSON.parse(text) as Record<string, Record<string, string> | undefined>, () => null)
  if (pkg) {
    const deps = { ...(pkg.dependencies ?? {}), ...(pkg.devDependencies ?? {}) }
    scriptFramework = 'vitest' in deps ? 'vitest' : 'jest' in deps ? 'jest' : null
  }
  const pyFiles = files.filter((f) => /(^|\/)(test_\w+|\w+_test)\.py$/.test(f))
  const pyConfig = files.some((f) => /(^|\/)(pytest\.ini|conftest\.py)$/.test(f)) || (await readFile(join(folder, 'pyproject.toml'), 'utf8').catch(() => '')).includes('pytest')
  const frameworks: TestFramework[] = []
  if (dotnetTargets.length) frameworks.push('dotnet')
  if (scriptFramework) frameworks.push(scriptFramework)
  if (pyFiles.length || pyConfig) frameworks.push('pytest')
  return { frameworks, dotnetTargets, scriptFramework, csFiles: files.filter((f) => /\.cs$/i.test(f)), csprojs, pyFiles, truncated }
}

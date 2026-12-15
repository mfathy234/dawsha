import { isAbsolute, join, relative, sep } from 'node:path'
import { canonicalPath } from '../canonicalPath'
import { isSafeTestFile } from '../debug/testConfig'
import type { TestCase } from '../../shared/testingIpc'

export const isSafeSelectionId = (id: string): boolean => id.length > 0 && !id.startsWith('-') && !id.includes('\0')

export async function insideCheckout(folder: string, file: string): Promise<boolean> {
  if (!isSafeTestFile(file)) return false
  const root = await canonicalPath(folder)
  const real = await canonicalPath(join(root, file))
  const rel = relative(root, real)
  return rel !== '' && !rel.startsWith(`..${sep}`) && rel !== '..' && !isAbsolute(rel)
}


export type Selection = { ok: true; tests: TestCase[]; wholeFiles: string[] } | { ok: false; error: string }

/** Resolves a requested selection against the tests discovered for the folder; nothing the request says about a test is trusted except its id. */
export async function resolveSelection(folder: string, discovered: ReadonlyMap<string, TestCase> | undefined, ids: readonly string[], wholeFiles: readonly string[]): Promise<Selection> {
  if (!ids.length) return { ok: true, tests: [], wholeFiles: [] }
  if (!discovered) return { ok: false, error: 'Refresh the test list before running a selection of tests.' }
  const tests: TestCase[] = []
  for (const id of ids) {
    const test = discovered.get(id)
    if (!isSafeSelectionId(id) || !test) return { ok: false, error: `"${id.slice(0, 80)}" is not one of the tests found in this project. Refresh the test list and try again.` }
    if (test.file && !(await insideCheckout(folder, test.file))) return { ok: false, error: `The test file "${test.file}" is not inside this project.` }
    tests.push(test)
  }
  const files = new Set(tests.map((test) => test.file).filter((file): file is string => !!file))
  return { ok: true, tests, wholeFiles: wholeFiles.filter((file) => files.has(file)) }
}

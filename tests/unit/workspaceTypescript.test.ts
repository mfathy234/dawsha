import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, describe, expect, it } from 'vitest'
import { createWorkspaceTypescript, tsserverOf } from '../../src/main/lsp/workspaceTypescript'

const dirs: string[] = []
const temp = (): string => { const dir = mkdtempSync(join(tmpdir(), 'dawsha-wts-')); dirs.push(dir); return dir }
afterEach(() => { for (const dir of dirs.splice(0)) rmSync(dir, { recursive: true, force: true }) })

describe('the choice to run a project\'s own TypeScript', () => {
  it('is off until approved in the app data, and a file inside the repository changes nothing', () => {
    const data = temp()
    const repo = temp()
    mkdirSync(join(repo, 'node_modules', 'typescript', 'lib'), { recursive: true })
    writeFileSync(tsserverOf(repo), '')
    mkdirSync(join(repo, '.dawsha'), { recursive: true })
    writeFileSync(join(repo, '.dawsha', 'lsp.json'), JSON.stringify({ typescript: 'workspace' }))
    const store = createWorkspaceTypescript(join(data, 'choice.json'))
    expect(store.candidate(repo)).toBe(tsserverOf(repo))
    expect(store.approved(repo, tsserverOf(repo))).toBe(false)
    expect(store.approve(repo)).toBe(tsserverOf(repo))
    expect(store.approved(repo, tsserverOf(repo))).toBe(true)
    expect(createWorkspaceTypescript(join(data, 'choice.json')).approved(repo, tsserverOf(repo))).toBe(true)
    expect(store.approved(repo, join(repo, 'other', 'tsserver.js'))).toBe(false)
    store.revoke(repo)
    expect(store.approved(repo, tsserverOf(repo))).toBe(false)
  })

  it('asks again when the approved tsserver changes on disk, and for an approval saved without a digest', () => {
    const data = temp()
    const repo = temp()
    mkdirSync(join(repo, 'node_modules', 'typescript', 'lib'), { recursive: true })
    writeFileSync(tsserverOf(repo), 'one')
    const file = join(data, 'choice.json')
    const store = createWorkspaceTypescript(file)
    store.approve(repo)
    expect(store.approved(repo, tsserverOf(repo))).toBe(true)
    writeFileSync(tsserverOf(repo), 'two')
    expect(store.approved(repo, tsserverOf(repo))).toBe(false)
    store.approve(repo)
    expect(store.approved(repo, tsserverOf(repo))).toBe(true)
    writeFileSync(file, JSON.stringify({ [repo]: tsserverOf(repo) }))
    expect(store.approved(repo, tsserverOf(repo))).toBe(false)
  })

  it('asks again when the compiler tsserver loads changes while tsserver.js stays the same', () => {
    const repo = temp()
    const lib = join(repo, 'node_modules', 'typescript', 'lib')
    mkdirSync(lib, { recursive: true })
    writeFileSync(tsserverOf(repo), "require('./_tsserver.js')")
    writeFileSync(join(lib, '_tsserver.js'), 'compiler one')
    const store = createWorkspaceTypescript(join(temp(), 'choice.json'))
    store.approve(repo)
    expect(store.approved(repo, tsserverOf(repo))).toBe(true)
    writeFileSync(join(lib, '_tsserver.js'), 'compiler two, longer')
    expect(store.approved(repo, tsserverOf(repo))).toBe(false)
  })

  it('approves nothing for a project without its own TypeScript', () => {
    const store = createWorkspaceTypescript(join(temp(), 'choice.json'))
    expect(store.approve(temp())).toBeNull()
  })
})

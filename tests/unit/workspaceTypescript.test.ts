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

  it('approves nothing for a project without its own TypeScript', () => {
    const store = createWorkspaceTypescript(join(temp(), 'choice.json'))
    expect(store.approve(temp())).toBeNull()
  })
})

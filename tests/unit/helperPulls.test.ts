import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mergePullLists } from '../../src/shared/inventoryPulls'
import type { PullEntry } from '../../src/shared/chatInventory'
import { parseInventory } from '../../src/shared/inventoryParse'

let root = ''
vi.mock('../../src/main/transcriptExport', () => ({ locateSession: async () => ({ path: join(root, 'sess1.jsonl') }) }))

const entry = (n: number, state: PullEntry['state'], lastAt: number, title = ''): PullEntry => ({ key: `https://github.com/a/b/pull/${n}`, url: `https://github.com/a/b/pull/${n}`, host: 'github', repo: 'a/b', number: n, title, state, lastAt })

describe('mergePullLists', () => {
  it('merges the same link, keeps the furthest state, newest first', () => {
    const merged = mergePullLists([[entry(1, 'seen', 5), entry(2, 'opened', 9)], [entry(1, 'merged', 7, 'T')]])
    expect(merged.map((p) => [p.number, p.state, p.title, p.lastAt])).toEqual([[2, 'opened', '', 9], [1, 'merged', 'T', 7]])
  })

  it('caps the list', () => {
    expect(mergePullLists([[entry(1, 'seen', 1), entry(2, 'seen', 2), entry(3, 'seen', 3)]], 2).map((p) => p.number)).toEqual([3, 2])
  })
})

describe('pulls opened by sub-agents', () => {
  const line = (value: unknown): string => JSON.stringify(value)
  const gh = (at: number, id: string, cwd: string, command: string, out: string): string =>
    [
      line({ type: 'assistant', timestamp: new Date(at).toISOString(), cwd, message: { content: [{ type: 'tool_use', id, name: 'Bash', input: { command } }] } }),
      line({ type: 'user', timestamp: new Date(at + 1000).toISOString(), message: { content: [{ type: 'tool_result', tool_use_id: id, content: out }] } })
    ].join('\n') + '\n'

  beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'helper-pulls-'))
    mkdirSync(join(root, 'sess1', 'subagents'), { recursive: true })
  })
  afterEach(() => rmSync(root, { recursive: true, force: true }))

  it('reads each sub-agent transcript and resolves its pulls against its own folder', async () => {
    const repo = join(root, 'repo')
    mkdirSync(repo)
    execFileSync('git', ['init', '-q'], { cwd: repo })
    execFileSync('git', ['remote', 'add', 'origin', 'https://github.com/acme/app.git'], { cwd: repo })
    const dir = join(root, 'sess1', 'subagents')
    writeFileSync(join(root, 'sess1.jsonl'), '')
    writeFileSync(join(dir, 'agent-aa.meta.json'), '{}')
    writeFileSync(join(dir, 'agent-aa.jsonl'), gh(Date.UTC(2026, 11, 1), 'c1', repo, 'gh pr create --title T', 'https://github.com/acme/app/pull/9'))
    const { readHelperPulls } = await import('../../src/main/helperInventory')
    const { resolveInventoryPulls } = await import('../../src/main/inventoryGit')
    const main = parseInventory('claude', gh(Date.UTC(2026, 11, 1, 1), 'm1', repo, 'gh pr create --title M', 'https://github.com/acme/app/pull/3'))
    const subs = await readHelperPulls('sess1', repo, Date.now())
    expect(subs).toHaveLength(1)
    const pulls = await resolveInventoryPulls(main, Date.now(), subs)
    expect(pulls.map((p) => [p.number, p.state])).toEqual([[3, 'opened'], [9, 'opened']])
  })

  it('reuses the helper list readHelpers already made instead of listing the folder again', async () => {
    const dir = join(root, 'sess2', 'subagents')
    mkdirSync(dir, { recursive: true })
    writeFileSync(join(root, 'sess2.jsonl'), '')
    writeFileSync(join(dir, 'agent-bb.meta.json'), '{}')
    writeFileSync(join(dir, 'agent-bb.jsonl'), gh(Date.UTC(2026, 11, 1), 'c1', root, 'gh pr create --title T', 'https://github.com/acme/app/pull/9'))
    const { readHelperPulls, readHelpers } = await import('../../src/main/helperInventory')
    const first = await readHelpers('sess2', root, [])
    expect(first.agents).toHaveLength(1)
    expect(await readHelperPulls('sess2', root, Date.now(), [])).toEqual([])
    expect(await readHelperPulls('sess2', root, Date.now(), first.agents)).toHaveLength(1)
  })
})

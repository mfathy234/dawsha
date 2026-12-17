import { mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, describe, expect, it } from 'vitest'
import { writeRelayText } from '../../src/main/relayFiles'
import { parseRelayTextRequest, relayFileName, staleRelayFiles } from '../../src/shared/relayFiles'

const roots: string[] = []
afterEach(() => roots.splice(0).forEach((root) => rmSync(root, { recursive: true, force: true })))
const root = (): string => {
  const dir = mkdtempSync(join(tmpdir(), 'relay-files-'))
  roots.push(dir)
  return dir
}

describe('parseRelayTextRequest', () => {
  it('accepts a known agent, a safe relay id and some text', () => {
    expect(parseRelayTextRequest({ relayId: 'r-1', agent: 'codex', kind: 'first', text: 'hi' })).toEqual({ relayId: 'r-1', agent: 'codex', kind: 'first', text: 'hi' })
  })

  it('refuses a path in the id, an unknown agent, a bad kind and empty text', () => {
    for (const bad of [{ relayId: '../x', agent: 'codex', kind: 'first', text: 'hi' }, { relayId: 'r', agent: 'bash', kind: 'first', text: 'hi' }, { relayId: 'r', agent: 'codex', kind: 'x', text: 'hi' }, { relayId: 'r', agent: 'codex', kind: 'first', text: '  ' }, null, 4]) {
      expect(parseRelayTextRequest(bad)).toBeNull()
    }
  })
})

describe('writeRelayText', () => {
  it('saves under the relay folder and returns the path', async () => {
    const dir = root()
    const result = await writeRelayText(dir, { relayId: 'r1', agent: 'claude', kind: 'return', text: 'catch up' }, new Date(2026, 11, 17, 9, 5, 3, 7))
    expect(result.status).toBe('saved')
    if (result.status !== 'saved') return
    expect(result.path).toBe(join(dir, 'r1', 'claude-return-20261217-090503007.md'))
    expect(readFileSync(result.path, 'utf8')).toBe('catch up')
  })

  it('keeps only the newest files of a relay', async () => {
    const dir = root()
    for (let index = 0; index < 33; index += 1) await writeRelayText(dir, { relayId: 'r1', agent: 'codex', kind: 'first', text: `t${index}` }, new Date(2026, 0, 1, 0, 0, index, 1))
    expect(readdirSync(join(dir, 'r1')).length).toBeLessThanOrEqual(31)
  })

  it('reports a bad request instead of writing', async () => {
    expect(await writeRelayText(root(), { relayId: '..', agent: 'codex', kind: 'first', text: 'x' })).toMatchObject({ status: 'error' })
  })
})

describe('names', () => {
  it('names a file by agent, kind and time', () => {
    expect(relayFileName('codex', 'first', new Date(2026, 0, 2, 3, 4, 5, 6))).toBe('codex-first-20260102-030405006.md')
  })

  it('lists the oldest markdown files beyond the limit', () => {
    const files = [{ name: 'a.md', modifiedAt: 1 }, { name: 'b.md', modifiedAt: 3 }, { name: 'c.md', modifiedAt: 2 }, { name: 'd.txt', modifiedAt: 0 }]
    expect(staleRelayFiles(files, 2)).toEqual(['a.md'])
  })
})

import { describe, expect, it } from 'vitest'
import { EMPTY_INVENTORY, type ChatInventory } from '../../src/shared/chatInventory'
import { inventorySectionKeys } from '../../src/shared/inventoryKeys'

const base: ChatInventory = {
  plan: { title: 'Fix', steps: [{ text: 'A', status: 'pending' }], updatedAt: 1 },
  connectors: [{ key: 'github', name: 'GitHub', server: 'github', count: 1, failed: 0, lastAt: 1, calls: [] }],
  files: [{ path: '/a.ts', reads: 1, edits: 0, created: false, added: 0, removed: 0, lastAt: 1, byHelper: false, viaShell: false, seenByGit: false }],
  skills: [{ name: 'pdf', uses: 1, lastAt: 1, via: 'tool' }],
  failedServers: [],
  artifacts: [],
  pulls: [],
  helperNotes: [],
  helpers: [],
  commands: { count: 1, failed: 0, recent: [{ id: 'b1', text: 'npm test', description: '', at: 1, failed: false, byHelper: false }] },
  activity: { startedAt: 1, commits: [], runs: [], folders: [] }
}

describe('inventorySectionKeys', () => {
  it('moves only the key of the section that changed', () => {
    const before = inventorySectionKeys(base)
    const after = inventorySectionKeys({ ...base, files: [{ ...base.files[0], edits: 1, added: 3 }] })
    expect(after.files).not.toBe(before.files)
    expect([after.todo, after.connectors, after.skills]).toEqual([before.todo, before.connectors, before.skills])
  })

  it('moves the to-do key when a step changes status, even at the same time', () => {
    const done = { ...base, plan: { ...base.plan, steps: [{ text: 'A', status: 'completed' as const }] } }
    expect(inventorySectionKeys(done).todo).not.toBe(inventorySectionKeys(base).todo)
  })

  it('moves the connector key on a new call or failure, and the skill key when a folder becomes known', () => {
    const called = { ...base, connectors: [{ ...base.connectors[0], count: 2, failed: 1 }] }
    expect(inventorySectionKeys(called).connectors).not.toBe(inventorySectionKeys(base).connectors)
    const found = { ...base, skills: [{ ...base.skills[0], path: '/skills/pdf/SKILL.md' }] }
    expect(inventorySectionKeys(found).skills).not.toBe(inventorySectionKeys(base).skills)
  })

  it('gives stable keys for an empty inventory', () => {
    expect(inventorySectionKeys(EMPTY_INVENTORY)).toEqual(inventorySectionKeys(EMPTY_INVENTORY))
  })
})

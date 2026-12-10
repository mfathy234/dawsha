import { describe, expect, it } from 'vitest'
import type { Collection, HttpApproval } from '../../src/shared/http/types'
import { blankRequest } from '../../src/renderer/http/requestModel'
import { fromOpenTabs, toOpenTabs } from '../../src/renderer/http/tabsPersist'
import { openTab, emptyTabs } from '../../src/renderer/http/tabsModel'
import { usesKeychain } from '../../src/renderer/http/approvalInfo'
import { httpUi } from '../../src/renderer/http/httpState'

const none = { preRequest: '', postResponse: '' }

describe('saved HTTP tabs', () => {
  it('round-trips open tabs and the active one', () => {
    const a = blankRequest('A')
    const b = { ...blankRequest('B'), url: 'http://x/b' }
    const state = openTab(openTab(emptyTabs, { id: a.id, draft: a, baseline: a, collectionId: 'c', parentId: null }), { id: b.id, draft: b, baseline: null, collectionId: null, parentId: null })
    const restored = fromOpenTabs(JSON.parse(JSON.stringify(toOpenTabs(state))))
    expect(restored).toEqual(state)
  })

  it('falls back to the first tab when the saved active tab is gone', () => {
    const a = blankRequest('A')
    expect(fromOpenTabs({ tabs: [{ id: a.id, draft: a, baseline: null, collectionId: null, parentId: null }], activeId: 'gone' }).activeId).toBe(a.id)
    expect(fromOpenTabs({ tabs: [], activeId: null })).toEqual({ tabs: [], activeId: null })
  })
})

describe('approval auth line', () => {
  const approval = (requestName: string | null): HttpApproval => ({ id: 'a', caller: { kind: 'agent', paneId: 'p', agent: 'claude', title: 't' }, environmentName: 'local', method: 'POST', url: 'http://x', bodyPreview: '', requestName })
  const collection = (token: string): Collection => ({ id: 'c', name: 'C', dir: '', auth: { type: 'bearer', token }, scripts: none, variables: [], order: ['r'], folders: {}, requests: { r: { ...blankRequest('Purchase'), id: 'r', auth: { type: 'inherit' } } } })
  const load = (token: string, type: 'secret' | 'default'): void => {
    httpUi.set({ workspace: { projectDir: null, collections: [collection(token)], environments: [{ id: 'e', name: 'local', variables: [{ key: 'token', type, sharedValue: '', currentValue: 'x', enabled: true }] }], globals: [], activeEnvironmentId: 'e' } })
  }

  it('shows only when the effective auth uses a secret variable', () => {
    load('{{token}}', 'secret')
    expect(usesKeychain(approval('Purchase'))).toBe(true)
    expect(usesKeychain(approval(null))).toBe(false)
    expect(usesKeychain(approval('Unknown'))).toBe(false)
    load('{{token}}', 'default')
    expect(usesKeychain(approval('Purchase'))).toBe(false)
    load('plain', 'secret')
    expect(usesKeychain(approval('Purchase'))).toBe(false)
  })
})

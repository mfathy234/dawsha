import { describe, expect, it } from 'vitest'
import { blankRequest } from '../../src/renderer/http/requestModel'
import { activeTab, activateTab, closeTab, cycleTab, editDraft, emptyTabs, isDirty, markSaved, openTab, savedTabId, type RequestTab } from '../../src/renderer/http/tabsModel'

const tab = (id: string, name = id): RequestTab => {
  const request = { ...blankRequest(name), id }
  return { id, draft: request, baseline: request, collectionId: null, parentId: null }
}

describe('HTTP tabs', () => {
  it('opens a tab once and activates it again instead of duplicating', () => {
    const state = openTab(openTab(emptyTabs, tab('a')), tab('b'))
    expect(state.tabs.map((entry) => entry.id)).toEqual(['a', 'b'])
    expect(openTab(state, tab('a')).activeId).toBe('a')
    expect(openTab(state, tab('a')).tabs).toHaveLength(2)
  })

  it('closes the active tab and moves to its neighbour', () => {
    const state = openTab(openTab(openTab(emptyTabs, tab('a')), tab('b')), tab('c'))
    expect(closeTab(activateTab(state, 'b'), 'b').activeId).toBe('c')
    expect(closeTab(state, 'c').activeId).toBe('b')
    expect(closeTab(closeTab(closeTab(state, 'a'), 'b'), 'c')).toEqual({ tabs: [], activeId: null })
    expect(closeTab(state, 'a').activeId).toBe('c')
  })

  it('marks a tab dirty once its draft differs from the baseline', () => {
    let state = openTab(emptyTabs, tab('a'))
    expect(isDirty(activeTab(state)!)).toBe(false)
    state = editDraft(state, 'a', (draft) => ({ ...draft, url: 'https://x.test' }))
    expect(isDirty(activeTab(state)!)).toBe(true)
  })

  it('treats a pasted request with no baseline as unsaved until it is saved', () => {
    const pasted: RequestTab = { ...tab('p'), baseline: null }
    let state = openTab(emptyTabs, pasted)
    expect(isDirty(activeTab(state)!)).toBe(true)
    const saved = { ...pasted.draft, name: 'Pasted' }
    state = markSaved(state, 'p', 'c1', null, saved)
    const now = activeTab(state)!
    expect(now.id).toBe(savedTabId('c1', saved.id))
    expect(isDirty(now)).toBe(false)
    expect(now.collectionId).toBe('c1')
  })

  it('cycles through tabs and wraps', () => {
    const state = openTab(openTab(emptyTabs, tab('a')), tab('b'))
    expect(cycleTab(state, 1).activeId).toBe('a')
    expect(cycleTab(cycleTab(state, 1), -1).activeId).toBe('b')
  })
})

import type { HttpRequest } from '../../shared/http/types'
import { sameRequest } from './requestModel'

export interface RequestTab {
  id: string
  draft: HttpRequest
  baseline: HttpRequest | null
  collectionId: string | null
  parentId: string | null
}

export interface TabsState {
  tabs: readonly RequestTab[]
  activeId: string | null
}

export const emptyTabs: TabsState = { tabs: [], activeId: null }

export const savedTabId = (collectionId: string, requestId: string): string => `${collectionId}:${requestId}`

export const isDirty = (tab: RequestTab): boolean => tab.baseline === null || !sameRequest(tab.draft, tab.baseline)

export const isSaved = (tab: RequestTab): boolean => tab.collectionId !== null

export const activeTab = (state: TabsState): RequestTab | null => state.tabs.find((tab) => tab.id === state.activeId) ?? null

export function openTab(state: TabsState, tab: RequestTab): TabsState {
  if (state.tabs.some((existing) => existing.id === tab.id)) return { ...state, activeId: tab.id }
  return { tabs: [...state.tabs, tab], activeId: tab.id }
}

export function closeTab(state: TabsState, id: string): TabsState {
  const at = state.tabs.findIndex((tab) => tab.id === id)
  if (at < 0) return state
  const tabs = state.tabs.filter((tab) => tab.id !== id)
  if (state.activeId !== id) return { tabs, activeId: state.activeId }
  const next = tabs[Math.min(at, tabs.length - 1)] ?? null
  return { tabs, activeId: next?.id ?? null }
}

export const activateTab = (state: TabsState, id: string): TabsState => (state.tabs.some((tab) => tab.id === id) ? { ...state, activeId: id } : state)

export function editDraft(state: TabsState, id: string, change: (draft: HttpRequest) => HttpRequest): TabsState {
  return { ...state, tabs: state.tabs.map((tab) => (tab.id === id ? { ...tab, draft: change(tab.draft) } : tab)) }
}

export function markSaved(state: TabsState, id: string, collectionId: string, parentId: string | null, request: HttpRequest): TabsState {
  const newId = savedTabId(collectionId, request.id)
  const tabs = state.tabs.map((tab) => (tab.id === id ? { id: newId, draft: request, baseline: request, collectionId, parentId } : tab))
  return { tabs, activeId: state.activeId === id ? newId : state.activeId }
}

export function cycleTab(state: TabsState, step: 1 | -1): TabsState {
  if (state.tabs.length === 0) return state
  const at = state.tabs.findIndex((tab) => tab.id === state.activeId)
  const next = state.tabs[(at + step + state.tabs.length) % state.tabs.length]
  return { ...state, activeId: next.id }
}

export function dropMissing(state: TabsState, exists: (tab: RequestTab) => boolean): TabsState {
  const tabs = state.tabs.filter((tab) => tab.collectionId === null || exists(tab))
  if (tabs.length === state.tabs.length) return state
  return { tabs, activeId: tabs.some((tab) => tab.id === state.activeId) ? state.activeId : (tabs[0]?.id ?? null) }
}

export function refreshBaselines(state: TabsState, lookup: (tab: RequestTab) => HttpRequest | null): TabsState {
  return {
    ...state,
    tabs: state.tabs.map((tab) => {
      const fresh = tab.collectionId === null ? null : lookup(tab)
      if (!fresh || isDirty(tab)) return tab
      return { ...tab, draft: fresh, baseline: fresh }
    })
  }
}

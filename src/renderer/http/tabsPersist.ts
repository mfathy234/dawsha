import type { OpenTabs } from '../../shared/http/types'
import { http } from './httpClient'
import { httpUi } from './httpState'
import type { TabsState } from './tabsModel'

const SAVE_DELAY_MS = 500
let timer = 0
let lastSaved = ''

export const toOpenTabs = (state: TabsState): OpenTabs => ({
  tabs: state.tabs.map((tab) => ({ id: tab.id, draft: tab.draft, baseline: tab.baseline, collectionId: tab.collectionId, parentId: tab.parentId })),
  activeId: state.activeId
})

export const fromOpenTabs = (saved: OpenTabs): TabsState => ({
  tabs: saved.tabs.map((tab) => ({ ...tab })),
  activeId: saved.tabs.some((tab) => tab.id === saved.activeId) ? saved.activeId : (saved.tabs[0]?.id ?? null)
})

export const rememberSavedTabs = (saved: OpenTabs): void => {
  lastSaved = JSON.stringify(saved)
}

function flush(projectDir: string | null): void {
  const { loading, workspace, projectDir: current, tabs } = httpUi.state
  if (loading || !workspace || current !== projectDir) return
  const next = toOpenTabs(tabs)
  const serialized = JSON.stringify(next)
  if (serialized === lastSaved) return
  lastSaved = serialized
  void http().saveTabs(projectDir, next).catch(() => { lastSaved = '' })
}

export function startTabsPersistence(): void {
  httpUi.subscribe((scopes) => {
    if (!scopes.has('tabs') || httpUi.state.loading || !httpUi.state.workspace) return
    const projectDir = httpUi.state.projectDir
    window.clearTimeout(timer)
    timer = window.setTimeout(() => flush(projectDir), SAVE_DELAY_MS)
  })
}

import { focusPane, saveSettings } from '../actions'
import { toast } from '../components/toast'
import { store } from '../state'
import { http } from './httpClient'
import { httpUi } from './httpState'
import { defaultProjectDir, loadWorkspace, reloadWorkspace } from './httpWorkspace'
import { startTabsPersistence } from './tabsPersist'

let started = false
const seen = new Set<string>()

export function showHttpTab(paneId: string): void {
  focusPane(paneId)
  const sidePanel = { ...store.state.settings.sidePanel, tab: 'http' as const, open: true }
  store.set((state) => ({ ...state, settings: { ...state.settings, sidePanel } }))
  void saveSettings({ sidePanel })
}

function announce(approvals: readonly { id: string; caller: { paneId: string; agent: string } }[]): void {
  for (const approval of approvals) {
    if (seen.has(approval.id)) continue
    seen.add(approval.id)
    const state = store.state
    const showing = state.view === 'grid' && state.focusedId === approval.caller.paneId && state.settings.sidePanel.tab === 'http' && state.settings.sidePanel.open
    if (showing) continue
    const agent = approval.caller.agent.charAt(0).toUpperCase() + approval.caller.agent.slice(1)
    toast(`${agent} wants to send an HTTP request.`, 'info', { label: 'Review', run: () => showHttpTab(approval.caller.paneId) }, { source: 'http', target: { type: 'view', view: 'http' } })
  }
}

export function ensureStarted(): void {
  if (started) return
  started = true
  const api = http()
  api.onHistory(() => void api.history(httpUi.state.projectDir, { limit: 200 }).then((history) => httpUi.set({ history }, 'side')))
  api.onWorkspaceChanged((dir) => {
    if (dir === httpUi.state.projectDir) void reloadWorkspace()
  })
  api.onApproval((approvals) => {
    httpUi.set({ approvals }, 'chrome', 'side')
    announce(approvals)
  })
  void api.approvals().then((approvals) => {
    httpUi.set({ approvals }, 'chrome', 'side')
    announce(approvals)
  })
  startTabsPersistence()
  void loadWorkspace(defaultProjectDir())
}

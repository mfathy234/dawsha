import type { HttpRequest, KeyValue } from '../../shared/http/types'
import { confirmDialog } from '../components/dialogs'
import { toast } from '../components/toast'
import { http } from './httpClient'
import { httpUi, currentTab, type ConsoleLine, type ReqTab, type Scope } from './httpState'
import { openBlankTab, openDraft, reloadWorkspace } from './httpWorkspace'
import { looksLikeCurl } from './curlDetect'
import { newId, splitQuery, syncPathVariables } from './requestModel'
import { activateTab, closeTab, cycleTab, editDraft, isDirty, markSaved, savedTabId, type RequestTab } from './tabsModel'
import { openSaveDialog } from './saveDialog'
import { closeSocket } from './websocketPane'
import { settleSend } from './sendFlow'

export function editActive(change: (draft: HttpRequest) => HttpRequest, ...scopes: Scope[]): void {
  const tab = currentTab()
  if (!tab) return
  httpUi.set((state) => ({ tabs: editDraft(state.tabs, tab.id, change) }), 'tabs', 'chrome', ...scopes)
}

export function setUrl(url: string): void {
  editActive((draft) => ({ ...draft, url, pathVariables: syncPathVariables(url, draft.pathVariables) }))
}

export function commitUrl(url: string): void {
  const split = splitQuery(url)
  if (split.params.length === 0 && url === split.url) return setUrl(url)
  editActive((draft) => ({ ...draft, url: split.url, params: [...draft.params, ...split.params], pathVariables: syncPathVariables(split.url, draft.pathVariables) }), 'request')
  httpUi.set({ reqTab: 'params' }, 'request')
}

export const setReqTab = (reqTab: ReqTab): void => httpUi.set({ reqTab }, 'request')

export function activate(id: string): void {
  httpUi.set((state) => ({ tabs: activateTab(state.tabs, id) }), 'tabs', 'request', 'response', 'chrome')
}

export const cycle = (step: 1 | -1): void => httpUi.set((state) => ({ tabs: cycleTab(state.tabs, step) }), 'tabs', 'request', 'response', 'chrome')

const omitKey = <T>(record: Record<string, T>, key: string): Record<string, T> => Object.fromEntries(Object.entries(record).filter(([name]) => name !== key))

export async function closeById(id: string): Promise<void> {
  const tab = httpUi.state.tabs.tabs.find((entry) => entry.id === id)
  if (!tab) return
  if (isDirty(tab) && (tab.collectionId !== null || tab.baseline === null || tab.draft.url !== '')) {
    const ok = await confirmDialog({ title: 'Close without saving?', body: `"${tab.draft.name}" has changes that are not saved.`, confirmLabel: `Close ${tab.draft.name}` })
    if (!ok) return
  }
  if (httpUi.state.responses[id]?.kind === 'sending') void http().cancel(httpUi.state.projectDir, tab.draft.id).catch(() => undefined)
  if (tab.draft.kind === 'websocket') void closeSocket(tab.draft.id)
  httpUi.set((state) => ({ tabs: closeTab(state.tabs, id), responses: omitKey(state.responses, id), baselines: omitKey(state.baselines, id) }), 'tabs', 'request', 'response', 'chrome')
  if (httpUi.state.tabs.tabs.length === 0) openBlankTab()
}

export async function saveActive(): Promise<void> {
  const tab = currentTab()
  const workspace = httpUi.state.workspace
  if (!tab || !workspace) return
  if (tab.collectionId !== null) {
    await http().saveRequest(httpUi.state.projectDir, tab.collectionId, tab.parentId, tab.draft)
    markActiveSaved(tab.id, tab.collectionId, tab.parentId, tab.draft)
    return void reloadWorkspace()
  }
  const picked = await openSaveDialog(tab.draft.name, workspace.collections)
  if (!picked) return
  const target = picked.newCollection ? { ...picked, collectionId: (await http().saveCollection(httpUi.state.projectDir, { id: newId('col'), name: picked.newCollection, auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, variables: [], order: [] })).id } : picked
  const request = { ...tab.draft, name: target.name }
  await http().saveRequest(httpUi.state.projectDir, target.collectionId, target.parentId, request)
  markActiveSaved(tab.id, target.collectionId, target.parentId, request)
  await reloadWorkspace()
  toast(`Saved ${request.name}.`, 'info')
}

function markActiveSaved(tabId: string, collectionId: string, parentId: string | null, request: HttpRequest): void {
  const moved = httpUi.state.responses[tabId]
  const pinned = httpUi.state.baselines[tabId]
  httpUi.set((state) => ({ tabs: markSaved(state.tabs, tabId, collectionId, parentId, request), responses: moved ? { ...state.responses, [savedTabId(collectionId, request.id)]: moved } : state.responses, baselines: pinned ? { ...omitKey(state.baselines, tabId), [savedTabId(collectionId, request.id)]: pinned } : state.baselines }), 'tabs', 'request', 'response', 'chrome')
}

export async function pasteCurl(text: string): Promise<boolean> {
  if (!looksLikeCurl(text)) return false
  const result = await http().parseCurl(text)
  if (!result.ok) {
    toast(result.error, 'error')
    return true
  }
  const split = splitQuery(result.request.url)
  openDraft({ ...result.request, url: split.url, params: [...result.request.params, ...split.params], pathVariables: syncPathVariables(split.url, result.request.pathVariables) })
  toast(`Imported ${result.request.method} with ${result.request.headers.length} headers.${result.movedToken ? ' The Bearer token moved to Authorization as {{token}}.' : ''}`, 'info')
  return true
}

function log(line: ConsoleLine): void {
  httpUi.set((state) => ({ consoleLines: [line, ...state.consoleLines].slice(0, 300) }), 'chrome')
}

export async function sendActive(): Promise<void> {
  const tab = currentTab()
  const workspace = httpUi.state.workspace
  if (!tab || !workspace || tab.draft.kind === 'websocket') return
  if (tab.draft.url.trim() === '') return void toast('Type a URL first.', 'info')
  if (httpUi.state.responses[tab.id]?.kind === 'sending') return
  const startedAt = Date.now()
  const requestId = tab.draft.id
  const liveTab = (): RequestTab | undefined => httpUi.state.tabs.tabs.find((entry) => entry.draft.id === requestId)
  const setResponse = (value: (typeof httpUi.state.responses)[string]): void => {
    const live = liveTab()
    if (!live) return
    const before = httpUi.state.responses[live.id]
    const next = value.kind === 'sending' && before && before.kind !== 'sending' && before.kind !== 'empty' ? { ...value, previous: before } : value
    httpUi.set((state) => ({ responses: { ...state.responses, [live.id]: next } }), 'response', 'request', 'chrome', 'side')
  }
  await settleSend(() => http().send({ projectDir: httpUi.state.projectDir, request: tab.draft, collectionId: tab.collectionId, environmentId: workspace.activeEnvironmentId, variables: undefined, caller: { kind: 'user' } }), tab.draft.method, startedAt, { open: () => liveTab() !== undefined, set: setResponse, log })
  void refreshHistory().catch(() => undefined)
}

export async function cancelActive(): Promise<void> {
  const tab = currentTab()
  if (!tab) return
  await http().cancel(httpUi.state.projectDir, tab.draft.id)
}

export async function refreshHistory(): Promise<void> {
  const history = await http().history(httpUi.state.projectDir, { limit: 200 })
  httpUi.set({ history }, 'side')
}

export async function saveAsExample(): Promise<void> {
  const tab = currentTab()
  const response = tab && httpUi.state.responses[tab.id]
  if (!tab || !response || response.kind !== 'done') return
  const { response: result } = response
  const name = `${result.status} ${result.statusText}`.trim()
  const example = { id: newId('ex'), name, status: result.status, headers: result.headers as KeyValue[], body: result.bodyText ?? '' }
  editActive((draft) => ({ ...draft, examples: [...draft.examples, example] }), 'request')
  toast(`Saved as example "${name}". Save the request to keep it.`, 'info')
}

export const toggleConsole = (): void => httpUi.set((state) => ({ consoleOpen: !state.consoleOpen }), 'chrome')

export const toggleCode = (): void => httpUi.set((state) => ({ drawer: state.drawer === 'code' ? null : 'code' }), 'chrome')

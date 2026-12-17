import type { HistoryEntry, HttpApproval, HttpResponse, HttpSettings, MockServer, SendFailureCode, Workspace } from '../../shared/http/types'
import { activeTab, emptyTabs, type RequestTab, type TabsState } from './tabsModel'
import type { ProjectTree } from './treeModel'

export type HttpPage = 'workspace' | 'env' | 'runner' | 'mocks' | 'history'
export type SideMode = 'collections'
export type ReqTab = 'params' | 'auth' | 'headers' | 'body' | 'scripts' | 'settings' | 'history'
export type ResTab = 'body' | 'cookies' | 'headers' | 'tests' | 'timing' | 'diff'
export type ResMode = 'pretty' | 'raw' | 'preview'
export type Layout = 'stack' | 'side'
export type Scope = 'tabs' | 'side' | 'request' | 'response' | 'chrome' | 'page'

export type ResponseState =
  | { kind: 'empty' }
  | { kind: 'sending'; startedAt: number; previous?: Exclude<ResponseState, { kind: 'sending' }> }
  | { kind: 'done'; response: HttpResponse; at: number }
  | { kind: 'error'; code: SendFailureCode; message: string; ms: number }

export interface ConsoleLine {
  at: number
  kind: 'request' | 'log' | 'warn' | 'error' | 'info'
  method?: string
  text: string
  status?: number | null
  ms?: number | null
}

export interface HttpUi {
  page: HttpPage
  side: SideMode
  projectDir: string | null
  workspace: Workspace | null
  /** The sidebar lists the collections of every project; opening one moves to its project. */
  allProjects: boolean
  everything: readonly ProjectTree[] | null
  loading: boolean
  loadError: string | null
  tabs: TabsState
  responses: Record<string, ResponseState>
  /** The response pinned as the baseline of a tab, kept in memory for the Diff tab. */
  baselines: Record<string, HttpResponse>
  envMode: 'editor' | 'matrix'
  reqTab: ReqTab
  resTab: ResTab
  resMode: ResMode
  scriptPhase: 'pre' | 'post'
  layout: Layout
  /** Share of the split given to the request, saved with the other layout choices. */
  split: number
  drawer: 'code' | null
  consoleOpen: boolean
  consoleLines: readonly ConsoleLine[]
  history: readonly HistoryEntry[]
  approvals: readonly HttpApproval[]
  mocks: readonly MockServer[]
  settings: HttpSettings | null
  closed: ReadonlySet<string>
  filter: string
  envEdit: string
  codeLanguage: 'curl' | 'fetch' | 'csharp' | 'python' | 'http'
  includeSecrets: boolean
  search: string
  bulkEdit: boolean
}

const PREFS_KEY = 'dawsha.http.ui'
const WIDE_VIEW = 1400
export const MIN_SPLIT = 0.25
export const MAX_SPLIT = 0.75
const PROJECT_KEY = 'dawsha.http.project'

interface Prefs {
  layout: Layout
  split?: number
  side: SideMode
  closed: string[]
  codeLanguage: HttpUi['codeLanguage']
}

function readPrefs(): Partial<Prefs> {
  try {
    return JSON.parse(window.localStorage.getItem(PREFS_KEY) ?? '{}') as Partial<Prefs>
  } catch {
    return {}
  }
}

export const savedProject = (): string | null | undefined => {
  try {
    const raw = window.localStorage.getItem(PROJECT_KEY)
    return raw === null ? undefined : raw === '' ? null : raw
  } catch {
    return undefined
  }
}

export function rememberProject(projectDir: string | null): void {
  try {
    window.localStorage.setItem(PROJECT_KEY, projectDir ?? '')
  } catch {
    return
  }
}

export function initialUi(): HttpUi {
  const prefs = readPrefs()
  return {
    page: 'workspace',
    side: 'collections',
    projectDir: null,
    workspace: null,
    allProjects: false,
    everything: null,
    loading: false,
    loadError: null,
    tabs: emptyTabs,
    responses: {},
    baselines: {},
    envMode: 'editor',
    reqTab: 'params',
    resTab: 'body',
    resMode: 'pretty',
    scriptPhase: 'post',
    layout: prefs.layout ? (prefs.layout === 'side' ? 'side' : 'stack') : typeof window !== 'undefined' && window.innerWidth > WIDE_VIEW ? 'side' : 'stack',
    split: typeof prefs.split === 'number' ? Math.min(MAX_SPLIT, Math.max(MIN_SPLIT, prefs.split)) : 0.5,
    drawer: null,
    consoleOpen: false,
    consoleLines: [],
    history: [],
    approvals: [],
    mocks: [],
    settings: null,
    closed: new Set(prefs.closed ?? []),
    filter: '',
    envEdit: 'globals',
    codeLanguage: prefs.codeLanguage ?? 'curl',
    includeSecrets: false,
    search: '',
    bulkEdit: false
  }
}

type Listener = (scopes: ReadonlySet<Scope>) => void

class HttpStore {
  private current: HttpUi = initialUi()
  private readonly listeners = new Set<Listener>()
  private pending = new Set<Scope>()
  private scheduled = false

  get state(): HttpUi {
    return this.current
  }

  set(change: Partial<HttpUi> | ((state: HttpUi) => Partial<HttpUi>), ...scopes: Scope[]): void {
    const patch = typeof change === 'function' ? change(this.current) : change
    this.current = { ...this.current, ...patch }
    for (const scope of scopes.length > 0 ? scopes : (['tabs', 'side', 'request', 'response', 'chrome', 'page'] as Scope[])) this.pending.add(scope)
    this.persist(patch)
    if (this.scheduled) return
    this.scheduled = true
    queueMicrotask(() => this.flush())
  }

  flush(): void {
    this.scheduled = false
    const scopes = this.pending
    this.pending = new Set()
    for (const listener of [...this.listeners]) listener(scopes)
  }

  subscribe(listener: Listener): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  private persist(patch: Partial<HttpUi>): void {
    if (!('layout' in patch || 'split' in patch || 'side' in patch || 'closed' in patch || 'codeLanguage' in patch)) return
    const prefs: Prefs = { layout: this.current.layout, split: this.current.split, side: this.current.side, closed: [...this.current.closed], codeLanguage: this.current.codeLanguage }
    try {
      window.localStorage.setItem(PREFS_KEY, JSON.stringify(prefs))
    } catch {
      return
    }
  }
}

export const httpUi = new HttpStore()

export const currentTab = (): RequestTab | null => activeTab(httpUi.state.tabs)

export const currentResponse = (): ResponseState => {
  const tab = currentTab()
  return (tab && httpUi.state.responses[tab.id]) || { kind: 'empty' }
}

export const activeEnvironmentName = (): string => {
  const { workspace } = httpUi.state
  return workspace?.environments.find((entry) => entry.id === workspace.activeEnvironmentId)?.name ?? 'No environment'
}

import type { AccountStatus, DevopsAction, DevopsApi, DevopsResult, ProjectDelivery, PullRequestDetail, ReviewThread } from '../../shared/devops'
import { store } from '../state'
import { api as grid } from '../api'

const ok = <T>(value: T): DevopsResult<T> => ({ ok: true, value })
const missing = (): DevopsResult<never> => ({ ok: false, error: 'This fixture does not exist.' })
/** Screenshot tests set this to catch the loading state. */
const fixtureDelay = (): Promise<void> => new Promise(resolve => setTimeout(resolve, Number(localStorage.getItem('dawsha.devops.fake.delay')) || 0))

export function createFakeDevops() {
  let accounts: AccountStatus[] = [
    { provider: 'github', host: 'github.com', state: 'connected', account: 'sam', via: 'cli' },
    { provider: 'azure', host: 'dev.azure.com', org: 'fixture', state: 'signedOut', command: 'az login' }
  ]
  const branch = 'feature/retry'
  let pull: PullRequestDetail = {
    id: 42, title: 'Make retries safe', description: 'Reuse the key when a request retries.', author: 'Alex',
    branch, target: 'main', headSha: 'a'.repeat(40), url: 'https://github.com/team/app/pull/42',
    reviewers: [{ name: 'Sam', vote: 'waiting' }, { name: 'Maya', vote: 'requestChanges' }],
    pipeline: 'failed', isMine: true, waitingOnMe: false, newComments: 1,
    files: [{ path: 'src/purchase.ts', patch: '@@ -1,3 +1,4 @@\n export function purchase() {\n-  const key = randomKey()\n+  const key = request.key\n+  return key\n }' },
      { path: 'tests/purchase.test.ts', patch: '@@ -1 +1,2 @@\n test("purchase", run)\n+test("retry", retry)' }],
    threads: [{ id: 'thread-7', anchor: { path: 'src/purchase.ts', side: 'RIGHT', line: 2 }, resolved: false,
      comments: [{ id: '7', author: 'Maya', text: 'Please cover retry behavior.', date: '' }] }],
    pipelines: [{ id: '29', name: 'Desktop checks #29', status: 'failed', rerunnable: true }]
  }
  const item = { id: 19, title: 'Cover retry behavior', state: 'New', type: 'User Story', url: 'https://github.com/team/app/issues/19', description: 'Write a retry regression test.', criteria: 'Reuse the request key.', iteration: 'Sprint 42' }
  const projects = (): ProjectDelivery[] => store.state.settings.projects.map((project, index) => ({
    id: project.id, name: project.name, provider: index === 0 ? 'github' : 'azure', host: index === 0 ? 'github.com' : 'dev.azure.com',
    org: index === 0 ? undefined : 'fixture',
    prs: index === 0 ? [{ ...structuredClone(pull), workItems: [{ id: 19, title: item.title }] }, { ...pull, id: 43, title: 'Review the receipt summary', isMine: false, waitingOnMe: true, reviewers: [], newComments: 0 },
      { ...pull, id: 44, title: 'Document retry behavior', isMine: true, pipeline: 'running', waitingOnMe: false, reviewers: [{ name: 'Sam', vote: 'approve', isMe: true }], lastCommentByMe: true, unreadSinceMine: 0 },
      { ...pull, id: 45, title: 'Add request tracing', isMine: true, pipeline: 'passed', waitingOnMe: false, reviewers: [{ name: 'Maya', vote: 'approve' }], lastCommentByMe: false, unreadSinceMine: 0 }] : [],
    items: index === 0 ? [item] : [], environments: index === 0 ? [{ environment: 'Dev', branch, status: 'Succeeded' }] : [], unavailable: index > 0
  }))
  const actions: DevopsAction[] = []
  let diffLoads = 0
  const comment = (text: string) => ({ id: String(actions.length), author: 'You', text, date: '' })
  const api: DevopsApi = {
    async accounts() { return ok(structuredClone(accounts)) },
    async projects() { await fixtureDelay(); return ok(projects()) },
    async saveToken(provider, host, _token, org) {
      const account: AccountStatus = { provider, host, org, hasToken: true, state: 'connected', via: 'token', account: 'sam' }
      accounts = accounts.map(candidate => candidate.provider === provider && candidate.host === host && candidate.org === org ? account : candidate)
      return ok(account)
    },
    async removeToken(provider, host, org) {
      const account: AccountStatus = { provider, host, org, state: 'signedOut' }
      accounts = accounts.map(candidate => candidate.provider === provider && candidate.host === host && candidate.org === org ? account : candidate)
      return ok(account)
    },
    async snapshot() { return ok({ accounts: structuredClone(accounts), projects: projects() }) },
    async pullRequest(ref, includeFiles = true) {
      await fixtureDelay()
      if (includeFiles) diffLoads++
      const pr = projects().find(project => project.id === ref.projectId)?.prs.find(pr => pr.id === ref.id)
      return pr ? ok({ ...structuredClone(pull), ...pr, files: includeFiles ? structuredClone(pull.files) : [] }) : missing()
    },
    async reviewThreads() { return ok(structuredClone(pull.threads)) },
    async workItem(_projectId, id) { return id === item.id ? ok(item) : missing() },
    async boardItems(projectId, scope) {
      await fixtureDelay()
      if (projects()[0]?.id !== projectId) return ok([])
      const team = [
        { ...item, description: '', criteria: '', assignedTo: 'Sam', mine: true },
        { id: 21, title: 'Show receipts in Arabic', state: 'Active', type: 'Task', description: '', criteria: '', iteration: 'Sprint 42', assignedTo: 'Maya', mine: false },
        { id: 22, title: 'Retry button on failed payments', state: 'Resolved', type: 'Bug', description: '', criteria: '', iteration: 'Sprint 42', assignedTo: 'Alex', mine: false },
        { id: 23, title: 'Unassigned clean-up', state: 'New', type: 'Task', description: '', criteria: '', iteration: 'Sprint 42', assignedTo: '', mine: false }
      ]
      const later = [{ id: 30, title: 'Plan the refunds work', state: 'New', type: 'User Story', description: '', criteria: '', iteration: 'Sprint 43', assignedTo: 'Sam', mine: true }]
      return ok(scope === 'sprint' ? team : [...team, ...later])
    },
    async worktree(projectId, _source, short) {
      const project = store.state.settings.projects.find(candidate => candidate.id === projectId)
      return project ? ok(await grid.worktreeCreate(project.folder, short)) : missing()
    },
    async act(_ref, request) {
      actions.push(request)
      if (request.type === 'resolve' || request.type === 'reply') {
        pull = { ...pull, threads: pull.threads.map(thread => thread.id !== request.threadId ? thread
          : request.type === 'resolve' ? { ...thread, resolved: true } : { ...thread, comments: [...thread.comments, comment(request.text)] }) }
      } else if (request.type === 'review') {
        const threads: ReviewThread[] = request.comments.map((draft, index) => ({
          id: `draft-${actions.length}-${index}`, anchor: draft, resolved: false, comments: [comment(draft.text)]
        }))
        if (request.text) threads.push({ id: `overall-${actions.length}`, anchor: null, resolved: false, comments: [comment(request.text)] })
        pull = { ...pull, threads: [...pull.threads, ...threads], reviewers: [...pull.reviewers.filter(reviewer => reviewer.name !== 'You'), { name: 'You', vote: request.vote }] }
      } else {
        pull = { ...pull, pipeline: 'running', pipelines: pull.pipelines.map(pipeline => ({ ...pipeline, status: 'running', rerunnable: false })) }
      }
      return ok(undefined)
    }
  }
  return {
    api, actions,
    getDiffLoads: () => diffLoads,
    replaceReview: (patch: Partial<Pick<PullRequestDetail, 'headSha' | 'files' | 'threads' | 'url'>>) => { pull = { ...pull, ...patch } },
    setAccounts: (value: AccountStatus[]) => { accounts = value },
    setPipeline: (status: PullRequestDetail['pipeline']) => { pull = { ...pull, pipeline: status } },
    branchPr: (projectId: string, branch: string | null, id: number | null) => {
      const project = projects().find(project => project.id === projectId)
      return project?.prs.find(pr => id === null ? pr.branch === branch : pr.id === id) ?? null
    }
  }
}

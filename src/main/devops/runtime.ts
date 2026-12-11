import { ipcMain, type BrowserWindow, type IpcMainInvokeEvent } from 'electron'
import { join } from 'node:path'
import { DEVOPS_IPC, type DevopsAction, type DevopsResult, type DevopsSnapshot, type LineAnchor, type ProjectDelivery, type PrRef } from '../../shared/devops'
import { secretCipher } from '../secretCipher'
import type { SettingsStore } from '../settingsStore'
import { DevopsDirectory } from './directory'
import { DevopsError, type DevopsProvider } from './provider'
import { DevopsTokens } from './tokens'
import { deliveryWorktree } from './worktrees'

const object = (value: unknown): value is Record<string, unknown> => !!value && typeof value === 'object'
const id = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value) && value > 0
const string = (value: unknown, max: number): value is string => typeof value === 'string' && value.length <= max && !value.includes('\0')
const nonempty = (value: unknown, max: number): value is string => string(value, max) && value.trim().length > 0
const ref = (value: unknown): value is PrRef => object(value) && nonempty(value.projectId, 200) && id(value.id)
const anchor = (value: unknown): value is LineAnchor & { text: string } => object(value) && nonempty(value.path, 4000)
  && id(value.line) && (value.side === 'LEFT' || value.side === 'RIGHT') && nonempty(value.text, 32_000)

function action(value: unknown): value is DevopsAction {
  if (!object(value)) return false
  switch (value.type) {
    case 'reply': return nonempty(value.threadId, 200) && nonempty(value.text, 32_000)
    case 'resolve': return nonempty(value.threadId, 200)
    case 'rerun': return nonempty(value.pipelineId, 200)
    case 'review': return ['approve', 'requestChanges', 'comment'].some(vote => vote === value.vote)
      && string(value.text, 32_000) && Array.isArray(value.comments) && value.comments.length <= 100 && value.comments.every(anchor)
      && (value.headSha === undefined || (typeof value.headSha === 'string' && /^[0-9a-f]{40,64}$/i.test(value.headSha)))
      && (value.vote !== 'comment' || !!value.text.trim() || value.comments.length > 0)
    default: return false
  }
}

async function applyAction(provider: DevopsProvider, prId: number, request: DevopsAction): Promise<void> {
  switch (request.type) {
    case 'review':
      await provider.submitReview(prId, request.vote, request.text, request.comments, request.headSha)
      break
    case 'reply':
    case 'resolve': {
      const pr = await provider.getPullRequest(prId)
      const thread = pr.threads.find(candidate => candidate.id === request.threadId)
      if (!thread || !thread.anchor) throw new DevopsError('unavailable', 'This thread no longer exists in the pull request diff.')
      if (request.type === 'reply') await provider.replyToThread(prId, thread.id, request.text)
      else await provider.resolveThread(prId, thread.id)
      break
    }
    case 'rerun': {
      const pipeline = (await provider.listPipelinesForPr(prId)).find(candidate => candidate.id === request.pipelineId && candidate.rerunnable)
      if (!pipeline) throw new DevopsError('unavailable', 'This pipeline run is no longer available.')
      await provider.rerunPipeline(prId, pipeline.id)
      break
    }
  }
}

export function installDevops(getWindow: () => BrowserWindow | null, store: SettingsStore, appData: string) {
  const directory = new DevopsDirectory(() => store.get().projects, new DevopsTokens(join(appData, 'devops-tokens'), secretCipher), appData)
  let last: DevopsSnapshot | undefined
  let lastAt = 0
  let pending: Promise<DevopsSnapshot> | undefined
  let generation = 0
  let stopped = false
  const invalidate = (): void => { generation++; last = undefined; pending = undefined }

  const refresh = (force = true): Promise<DevopsSnapshot> => {
    if (pending) return pending
    if (!force && last && Date.now() - lastAt < interval * 60_000) return Promise.resolve(last)
    const request = generation
    pending = (async () => {
      const [accounts, detected] = await Promise.all([directory.accounts(), directory.list()])
      const projects = await Promise.all(detected.map(async (entry): Promise<ProjectDelivery> => {
        const project = directory.describe(entry)
        const base = { ...project, prs: [], items: [], environments: [], unavailable: false }
        if (!entry.remote) return base
        if (accounts.some(account => account.provider === entry.remote?.kind && account.host === entry.remote.host
          && (account.state === 'signedOut' || account.state === 'cliMissing'))) return { ...base, unavailable: true }
        try {
          const provider = await directory.provider(entry.remote, entry.project.folder)
          const [prs, items, environments] = await Promise.allSettled([provider.listMyPullRequests(), provider.myWorkItems(), provider.deployments()])
          return { ...base, prs: prs.status === 'fulfilled' ? prs.value : [], items: items.status === 'fulfilled' ? items.value : [],
            environments: environments.status === 'fulfilled' ? environments.value : [], unavailable: prs.status !== 'fulfilled' || items.status !== 'fulfilled' }
        } catch {
          return { ...base, unavailable: true }
        }
      }))
      const snapshot = { accounts, projects }
      if (request === generation) { last = snapshot; lastAt = Date.now() }
      return snapshot
    })().finally(() => { if (request === generation) pending = undefined })
    return pending
  }

  const projectSignature = (): string => JSON.stringify(store.get().projects.map(project => [project.id, project.folder, project.name]))
  let signature = projectSignature()
  let interval = store.get().devops.refreshMinutes
  let poll: NodeJS.Timeout
  const startPolling = (): void => {
    poll = setInterval(() => { if (!stopped && process.env.DAWSHA_OFFSCREEN !== '1' && store.get().projects.length) void refresh(false).catch(() => {}) }, interval * 60_000)
    poll.unref()
  }
  startPolling()
  const unsubscribe = store.onChange(settings => {
    const next = projectSignature()
    if (next !== signature) { signature = next; invalidate() }
    if (interval !== settings.devops.refreshMinutes) {
      clearInterval(poll)
      interval = settings.devops.refreshMinutes
      startPolling()
    }
  })

  const projectProvider = async (projectId: string): Promise<DevopsProvider> => {
    const entry = await directory.project(projectId)
    if (!entry?.remote) throw new DevopsError('unavailable', 'This project has no supported Git remote.')
    return directory.provider(entry.remote, entry.project.folder)
  }

  function handle<T>(channel: string, operation: (...args: unknown[]) => Promise<T>): void {
    ipcMain.handle(channel, async (event: IpcMainInvokeEvent, ...args: unknown[]): Promise<DevopsResult<T>> => {
      const window = getWindow()
      if (!window || window.isDestroyed() || event.sender !== window.webContents || event.senderFrame !== window.webContents.mainFrame) {
        return { ok: false, error: 'This window cannot access DevOps.' }
      }
      try {
        return { ok: true, value: await operation(...args) }
      } catch (error) {
        return { ok: false, error: error instanceof DevopsError ? error.message : 'DevOps could not complete the request. Check Connected accounts and try again.' }
      }
    })
  }
  handle(DEVOPS_IPC.snapshot, async force => refresh(force === true))
  handle(DEVOPS_IPC.projects, async () => (await directory.list()).map(entry => directory.describe(entry)))
  handle(DEVOPS_IPC.accounts, async () => {
    invalidate()
    return directory.accounts(true)
  })
  handle(DEVOPS_IPC.saveToken, async (kind, host, token) => {
    if ((kind !== 'github' && kind !== 'azure') || !nonempty(host, 253) || !nonempty(token, 4000) || /\s/.test(token)) throw new DevopsError('unavailable', 'Enter a valid personal access token.')
    const result = await directory.saveToken(kind, host, token)
    invalidate()
    return result
  })
  handle(DEVOPS_IPC.pullRequest, async value => {
    if (!ref(value)) throw new DevopsError('unavailable', 'Choose a pull request.')
    return (await projectProvider(value.projectId)).getPullRequest(value.id)
  })
  handle(DEVOPS_IPC.workItem, async (projectId, itemId) => {
    if (!nonempty(projectId, 200) || !id(itemId)) throw new DevopsError('unavailable', 'Choose a work item.')
    return (await projectProvider(projectId)).getWorkItem(itemId)
  })
  handle(DEVOPS_IPC.act, async (value, request) => {
    if (!ref(value) || !action(request)) throw new DevopsError('unavailable', 'This review action is invalid.')
    try {
      await applyAction(await projectProvider(value.projectId), value.id, request)
    } finally {
      invalidate()
    }
  })
  handle(DEVOPS_IPC.worktree, async (projectId, source, short) => {
    if (!nonempty(projectId, 200) || !object(source) || !nonempty(short, 12) || !(id(source.pr) !== id(source.item))) {
      throw new DevopsError('unavailable', 'Choose a pull request or work item for the session.')
    }
    const entry = await directory.project(projectId)
    if (!entry?.remote || !entry.remoteName) throw new DevopsError('unavailable', 'This project has no supported Git remote.')
    const provider = await directory.provider(entry.remote, entry.project.folder)
    return deliveryWorktree(entry.project.folder, entry.remoteName, provider, id(source.pr) ? { pr: source.pr } : { item: source.item as number }, short)
  })
  return {
    directory,
    stop: (): void => {
      stopped = true
      clearInterval(poll)
      unsubscribe()
      for (const channel of Object.values(DEVOPS_IPC)) ipcMain.removeHandler(channel)
    }
  }
}

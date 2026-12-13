import { ipcMain, type BrowserWindow, type IpcMainInvokeEvent } from 'electron'
import { join } from 'node:path'
import { actionableThread, deliverySnapshotTtl, DEVOPS_IPC, REQUEST_CHANGES_TEXT, type DevopsAction, type DevopsResult, type DevopsSnapshot, type LineAnchor, type ProjectDelivery, type PrRef } from '../../shared/devops'
import { secretCipher } from '../secretCipher'
import type { SettingsStore } from '../settingsStore'
import { DevopsDirectory } from './directory'
import { DevopsError, unavailableNote, type DevopsProvider } from './provider'
import { validAzureOrg } from './remote'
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

export async function applyAction(provider: DevopsProvider, prId: number, request: DevopsAction): Promise<void> {
  switch (request.type) {
    case 'review':
      if (provider.remote.kind === 'github' && request.vote === 'requestChanges' && !request.text.trim() && !request.comments.length) {
        throw new DevopsError('unavailable', REQUEST_CHANGES_TEXT)
      }
      await provider.submitReview(prId, request.vote, request.text, request.comments, request.headSha)
      break
    case 'reply':
    case 'resolve': {
      const thread = actionableThread(provider.remote.kind, request.threadId) ? await provider.getThread(prId, request.threadId) : undefined
      if (!thread) throw new DevopsError('unavailable', 'This thread is no longer available for review actions.')
      if (request.type === 'reply') await provider.replyToThread(prId, thread.id, request.text, thread)
      else await provider.resolveThread(prId, thread.id)
      break
    }
    case 'rerun': {
      if (provider.remote.kind === 'github') {
        const pipeline = (await provider.listPipelinesForPr(prId)).find(candidate => candidate.id === request.pipelineId && candidate.rerunnable)
        if (!pipeline) throw new DevopsError('unavailable', 'This pipeline run is no longer available.')
      }
      await provider.rerunPipeline(prId, request.pipelineId)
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
  const invalidate = (): void => { generation++; last = undefined; pending = undefined }

  const refresh = (mode: unknown): Promise<DevopsSnapshot> => {
    if (pending) return pending
    const ttl = deliverySnapshotTtl(mode, store.get().devops.refreshMinutes)
    if (mode !== true && last && Date.now() - lastAt < ttl) return Promise.resolve(last)
    const request = generation
    const startedAt = Date.now()
    pending = (async () => {
      const [accounts, detected] = await Promise.all([directory.accounts(), directory.list()])
      const projects = await Promise.all(detected.map(async (entry): Promise<ProjectDelivery> => {
        const project = directory.describe(entry)
        const base = { ...project, prs: [], items: [], environments: [], unavailable: false }
        if (!entry.remote) return base
        if (accounts.some(account => account.provider === entry.remote?.kind && account.host === entry.remote.host
          && account.org?.toLowerCase() === project.org?.toLowerCase()
          && (account.state === 'signedOut' || account.state === 'cliMissing'))) return { ...base, unavailable: true }
        try {
          const provider = await directory.provider(entry.remote, entry.project.folder)
          const [prs, items, environments] = await Promise.allSettled([provider.listMyPullRequests(), provider.myWorkItems(), provider.deployments()])
          const pulls = prs.status === 'fulfilled' ? prs.value : []
          const notices = new Set(pulls.flatMap(pr => pr.notices ?? []))
          if (prs.status === 'rejected') notices.add(unavailableNote(prs.reason, 'Pull requests', 'Code read'))
          if (items.status === 'rejected') notices.add(unavailableNote(items.reason, 'Work items', 'Work Items read'))
          if (environments.status === 'rejected') notices.add(provider.remote.kind === 'azure' && environments.reason instanceof DevopsError
            ? environments.reason.message : unavailableNote(environments.reason, 'Environments', 'Deployments read'))
          return { ...base, prs: pulls, items: items.status === 'fulfilled' ? items.value : [],
            environments: environments.status === 'fulfilled' ? environments.value : [], unavailable: notices.size > 0, notices: [...notices] }
        } catch {
          return { ...base, unavailable: true }
        }
      }))
      const snapshot = { accounts, projects }
      if (request === generation) { last = snapshot; lastAt = startedAt }
      return snapshot
    })().finally(() => { if (request === generation) pending = undefined })
    return pending
  }

  const projectSignature = (): string => JSON.stringify(store.get().projects.map(project => [project.id, project.folder, project.name]))
  let signature = projectSignature()
  const unsubscribe = store.onChange(() => {
    const next = projectSignature()
    if (next !== signature) { signature = next; invalidate() }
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
  handle(DEVOPS_IPC.snapshot, refresh)
  handle(DEVOPS_IPC.projects, async () => (await directory.list()).map(entry => directory.describe(entry)))
  handle(DEVOPS_IPC.accounts, async () => {
    invalidate()
    return directory.accounts(true)
  })
  function validOrg(org: unknown): org is string | undefined {
    return org === undefined || (nonempty(org, 253) && validAzureOrg(org))
  }
  handle(DEVOPS_IPC.saveToken, async (kind, host, token, org) => {
    if ((kind !== 'github' && kind !== 'azure') || !nonempty(host, 253) || !nonempty(token, 4000) || /\s/.test(token) || !validOrg(org)) throw new DevopsError('unavailable', 'Enter a valid personal access token.')
    const result = await directory.saveToken(kind, host, token, org)
    invalidate()
    return result
  })
  handle(DEVOPS_IPC.removeToken, async (kind, host, org) => {
    if ((kind !== 'github' && kind !== 'azure') || !nonempty(host, 253) || !validOrg(org)) throw new DevopsError('unavailable', 'Choose a connected account.')
    const result = await directory.removeToken(kind, host, org)
    invalidate()
    return result
  })
  handle(DEVOPS_IPC.pullRequest, async (value, includeFiles) => {
    if (!ref(value)) throw new DevopsError('unavailable', 'Choose a pull request.')
    return (await projectProvider(value.projectId)).getPullRequest(value.id, includeFiles !== false)
  })
  handle(DEVOPS_IPC.reviewThreads, async value => {
    if (!ref(value)) throw new DevopsError('unavailable', 'Choose a pull request.')
    return (await projectProvider(value.projectId)).listThreads(value.id)
  })
  handle(DEVOPS_IPC.workItem, async (projectId, itemId) => {
    if (!nonempty(projectId, 200) || !id(itemId)) throw new DevopsError('unavailable', 'Choose a work item.')
    return (await projectProvider(projectId)).getWorkItem(itemId)
  })
  handle(DEVOPS_IPC.boardItems, async (projectId, scope) => {
    if (!nonempty(projectId, 200) || (scope !== 'sprint' && scope !== 'open')) throw new DevopsError('unavailable', 'Choose a project.')
    return (await projectProvider(projectId)).boardWorkItems(scope)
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
      unsubscribe()
      for (const channel of Object.values(DEVOPS_IPC)) ipcMain.removeHandler(channel)
    }
  }
}

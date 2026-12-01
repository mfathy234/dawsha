import { worktreeOfPane } from '../shared/mergeBack'
import {
  CONFIRM_RISKS_TITLE,
  confirmRemovalBody,
  confirmRemovalTitle,
  confirmRisksBody,
  confirmRisksLabel,
  emptyText,
  nudgeText,
  removeLabel,
  resultSummary,
  shouldOfferCleanup,
  type CleanupListResult,
  type CleanupPlan,
  type CleanupResult
} from '../shared/worktreeCleanup'
import { api } from './api'
import { confirmDialog } from './components/dialogs'
import { toast } from './components/toast'
import { worktreeCleanupDialog } from './components/worktreeCleanupDialog'
import { worktreeResultsDialog } from './components/worktreeCleanupResults'
import { h } from './dom'
import { store } from './state'

const OFFERED_KEY = 'dawsha.worktreeCleanupOffered'
const NUDGE_DELAY_MS = 8000

/** The worktrees that panes are using right now; their sessions are open, so they are never offered. */
const openWorktreePaths = (): string[] => store.state.panes.flatMap((pane) => worktreeOfPane(pane)?.path ?? [])

const projectOf = (projectId: string) => store.state.settings.projects.find((project) => project.id === projectId)

function readOffered(): Record<string, number> {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(OFFERED_KEY) ?? '{}')
    return parsed && typeof parsed === 'object' && !Array.isArray(parsed) ? (parsed as Record<string, number>) : {}
  } catch {
    return {}
  }
}

function rememberOffered(projectId: string, count: number): void {
  try {
    localStorage.setItem(OFFERED_KEY, JSON.stringify({ ...readOffered(), [projectId]: count }))
  } catch {
    // Not remembering only means the notice may show once more.
  }
}

/** Branches whose pull request is known to be merged, with the commit it ended on. */
function mergedHeads(): Record<string, string> {
  const heads: Record<string, string> = {}
  for (const state of Object.values(store.state.prWatch)) {
    if (state.phase === 'merged' && state.headRef !== '' && state.headSha !== '') heads[state.headRef] = state.headSha
  }
  return heads
}

const listOptions = (refresh: boolean) => ({ refresh, mergedHeads: mergedHeads() })

/** The extra check before work is thrown away: names every worktree that may lose something. */
function confirmRisks(plan: CleanupPlan): Promise<boolean> {
  if (plan.risky.length === 0) return Promise.resolve(true)
  return confirmDialog({ title: CONFIRM_RISKS_TITLE, body: confirmRisksBody(plan.risky), confirmLabel: confirmRisksLabel(plan.risky) })
}

/** Names the folders that will be deleted, in the message and as a list, and the count on the button. */
function confirmRemoval(plan: CleanupPlan): Promise<boolean> {
  const list = h('ul', { class: 'wtc-confirm-list' }, ...plan.folders.map((folder) => h('li', {}, folder)))
  return confirmDialog({ title: confirmRemovalTitle(plan.items.length), body: confirmRemovalBody(plan), content: list, confirmLabel: removeLabel(plan.items.length) })
}

async function reportResult(result: Extract<CleanupResult, { ok: true }>, folders: string[]): Promise<void> {
  toast(resultSummary(result), result.failed.length > 0 ? 'error' : 'info')
  if (result.failed.length > 0) await worktreeResultsDialog(result, folders)
}

async function removeChosen(projectId: string, folder: string, name: string): Promise<void> {
  const listed = await api.worktreeCleanupList(folder, openWorktreePaths(), listOptions(false))
  if (!listed.ok) return toast(listed.error)
  if (listed.candidates.length === 0) return toast(emptyText(name), 'info')
  const refresh = (): Promise<CleanupListResult> => api.worktreeCleanupList(folder, openWorktreePaths(), listOptions(true))
  const choice = await worktreeCleanupDialog({ project: name, candidates: listed.candidates, refresh })
  if (!choice || choice.plan.items.length === 0) return
  if (!(await confirmRemoval(choice.plan)) || !(await confirmRisks(choice.plan))) return
  const result = await api.worktreeCleanupRun({ repo: folder, openPaths: openWorktreePaths(), items: choice.plan.items, mergedHeads: mergedHeads() })
  if (!result.ok) return toast(result.error)
  rememberOffered(projectId, 0)
  await reportResult(result, choice.plan.folders)
}

/** Project menu and command palette: lists the leftover worktrees of a project and removes the ticked ones. */
export async function openWorktreeCleanup(projectId: string): Promise<void> {
  const project = projectOf(projectId)
  if (!project) return
  try {
    await removeChosen(projectId, project.folder, project.name)
  } catch (error) {
    toast((error as Error).message || 'Could not clean up worktrees.')
  }
}

async function offerFor(projectId: string): Promise<boolean> {
  const project = projectOf(projectId)
  if (!project) return false
  const count = await api.worktreeCleanupCount(project.folder, openWorktreePaths())
  if (!shouldOfferCleanup(count, readOffered()[projectId] ?? 0)) return false
  rememberOffered(projectId, count)
  toast(nudgeText(project.name, count), 'info', { label: 'Clean up', run: () => void openWorktreeCleanup(projectId) })
  return true
}

/** A while after start: one notice for the first project with more than three leftover worktrees. */
export function installWorktreeNudge(): void {
  setTimeout(() => {
    void (async () => {
      for (const project of store.state.settings.projects) {
        try {
          if (await offerFor(project.id)) return
        } catch {
          // A project that cannot be read has nothing to offer.
        }
      }
    })()
  }, NUDGE_DELAY_MS)
}

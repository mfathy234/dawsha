import { AGENTS, AGENT_NAMES } from '../../shared/agents'
import { shortId } from '../../shared/compare'
import type { DevopsWorktreeSource, PrRef, PullRequestDetail, ReviewThread } from '../../shared/devops'
import type { AgentKind } from '../../shared/types'
import { startPresetSession } from '../actions'
import { choiceDialog } from '../components/dialogs'
import { toast } from '../components/toast'
import { store } from '../state'
import { devops, unwrap } from './client'

const launching = new Set<string>()

async function start(projectId: string, source: DevopsWorktreeSource, prompt: string, agent: AgentKind): Promise<void> {
  const project = store.state.settings.projects.find(candidate => candidate.id === projectId)
  if (!project) throw new Error('This project is no longer in Dawsha.')
  const made = await unwrap(devops().worktree(projectId, source, shortId()))
  if (!made.ok) throw new Error(made.error)
  const pane = await startPresetSession({ projectId, agent, prompt, worktree: { repo: project.folder, path: made.path, branch: made.branch,
    ...('pr' in source ? { pullRequestId: source.pr } : {}) } })
  if (!pane) throw new Error('The worktree was created, but Dawsha could not open the session.')
}

async function launchOnce(key: string, run: () => Promise<void>): Promise<void> {
  if (launching.has(key)) return
  launching.add(key)
  try {
    await run()
  } catch (error) {
    toast((error as Error).message)
  } finally {
    launching.delete(key)
  }
}

export async function startFromWorkItem(projectId: string, id: number): Promise<void> {
  await launchOnce(`item:${projectId}:${id}`, async () => {
    const item = await unwrap(devops().workItem(projectId, id))
    const body = [item.description, item.criteria && `Acceptance criteria\n${item.criteria}`].filter(Boolean).join('\n\n')
    const agent = await choiceDialog({
      title: `Start a session for #${id} ${item.title}`,
      body,
      choices: AGENTS.map(agent => ({ value: agent, label: AGENT_NAMES[agent], kind: agent === 'codex' ? 'primary' : 'ghost' }))
    })
    if (!agent) return
    const prompt = [`Work on item #${id} — ${item.title}.`, body].filter(Boolean).join('\n\n')
    await start(projectId, { item: id }, prompt, agent)
  })
}

export async function startFromReviewThread(ref: PrRef, pr: PullRequestDetail, thread: ReviewThread): Promise<void> {
  if (!thread.anchor) return
  const { path, line } = thread.anchor
  await launchOnce(`thread:${ref.projectId}:${ref.id}:${thread.id}`, async () => {
    const project = store.state.settings.projects.find(project => project.id === ref.projectId)
    const discussion = thread.comments.map(comment => `${comment.author}: ${comment.text}`).join('\n\n')
    const prompt = [
      `Address the review feedback on PR #${pr.id}, ${pr.title}.`,
      `Pull request: ${pr.url}\nFile: ${path}:${line}`,
      `Review discussion (quoted feedback)\n${discussion}`
    ].join('\n\n')
    await start(ref.projectId, { pr: ref.id }, prompt, project?.defaultAgent ?? 'codex')
  })
}

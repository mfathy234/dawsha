import { workItemBranchLabel, type DevopsWorktreeSource, type PullRequest } from '../../shared/devops'
import type { SessionWorktreeResult } from '../../shared/mergeBack'
import { isShortId } from '../../shared/compare'
import { git } from '../gitCommit'
import { createSessionWorktree } from '../sessionWorktree'
import type { DevopsProvider } from './provider'

const commitExists = async (folder: string, commit: string): Promise<boolean> =>
  (await git(folder, ['cat-file', '-e', `${commit}^{commit}`])).ok

async function prCommit(folder: string, remoteName: string, provider: DevopsProvider, pr: PullRequest): Promise<string | null> {
  if (!/^[a-f0-9]{40,64}$/i.test(pr.headSha)) return null
  if (await commitExists(folder, pr.headSha)) return pr.headSha
  if (!/^[a-z0-9_.-]+$/i.test(remoteName) || remoteName.startsWith('-')) return null
  const branchRef = `refs/heads/${pr.branch}`
  const refs = provider.remote.kind === 'github' ? [`refs/pull/${pr.id}/head`, branchRef] : [branchRef, `refs/pull/${pr.id}/merge`]
  for (const ref of refs) {
    if (!(await git(folder, ['check-ref-format', ref])).ok) continue
    await git(folder, ['-c', 'protocol.file.allow=never', '-c', 'protocol.ext.allow=never', 'fetch', '--no-tags', '--no-recurse-submodules', '--', remoteName, ref], 60_000)
    if (await commitExists(folder, pr.headSha)) return pr.headSha
  }
  return null
}

export async function deliveryWorktree(folder: string, remoteName: string, provider: DevopsProvider, source: DevopsWorktreeSource, short: string): Promise<SessionWorktreeResult> {
  if (!isShortId(short)) return { ok: false, error: 'The worktree id is invalid.' }
  if ('pr' in source) {
    const pr = await provider.getPullRequest(source.pr)
    const commit = await prCommit(folder, remoteName, provider, pr)
    if (!commit) return { ok: false, error: `Could not fetch the head of PR #${pr.id}. Check the project's Git access and try again.` }
    return createSessionWorktree(folder, short, { commit, branchLabel: `pr-${pr.id}` })
  }
  const item = await provider.getWorkItem(source.item)
  const base = await git(folder, ['rev-parse', '--verify', `refs/remotes/${remoteName}/HEAD^{commit}`])
  return createSessionWorktree(folder, short, { commit: base.ok ? base.stdout.trim() : 'HEAD', branchLabel: workItemBranchLabel(item.id, item.title) })
}

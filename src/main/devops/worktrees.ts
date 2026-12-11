import { workItemBranchLabel, type DevopsWorktreeSource, type PullRequest } from '../../shared/devops'
import type { SessionWorktreeResult } from '../../shared/mergeBack'
import { isShortId } from '../../shared/compare'
import { git } from '../gitCommit'
import { createSessionWorktree } from '../sessionWorktree'
import { branchName, type DevopsProvider } from './provider'

const commitExists = async (folder: string, commit: string): Promise<boolean> =>
  (await git(folder, ['cat-file', '-e', `${commit}^{commit}`])).ok
const networkOptions = ['-c', 'protocol.file.allow=never', '-c', 'protocol.ext.allow=never']
const safeRemoteName = (remote: string): boolean => /^[a-z0-9_.-]+$/i.test(remote) && !remote.startsWith('-')

async function prCommit(folder: string, remoteName: string, provider: DevopsProvider, pr: PullRequest): Promise<string | null> {
  if (!/^[a-f0-9]{40,64}$/i.test(pr.headSha)) return null
  if (await commitExists(folder, pr.headSha)) return pr.headSha
  if (!safeRemoteName(remoteName)) return null
  const branchRef = `refs/heads/${pr.branch}`
  const refs = provider.remote.kind === 'github' ? [`refs/pull/${pr.id}/head`, branchRef] : [branchRef, `refs/pull/${pr.id}/merge`]
  for (const ref of refs) {
    if (!(await git(folder, ['check-ref-format', ref])).ok) continue
    await git(folder, [...networkOptions, 'fetch', '--no-tags', '--no-recurse-submodules', '--', remoteName, ref], 60_000)
    if (await commitExists(folder, pr.headSha)) return pr.headSha
  }
  return null
}

export async function deliveryWorktree(folder: string, remoteName: string, provider: DevopsProvider, source: DevopsWorktreeSource, short: string): Promise<SessionWorktreeResult> {
  if (!isShortId(short)) return { ok: false, error: 'The worktree id is invalid.' }
  if ('pr' in source) {
    const pr = await provider.getPullRequest(source.pr, false)
    const commit = await prCommit(folder, remoteName, provider, pr)
    if (!commit) return { ok: false, error: `Could not fetch the head of PR #${pr.id}. Check the project's Git access and try again.` }
    return createSessionWorktree(folder, short, { commit, branchLabel: `pr-${pr.id}` })
  }
  if (!safeRemoteName(remoteName)) return { ok: false, error: 'The Git remote name is invalid.' }
  const item = await provider.getWorkItem(source.item)
  const trackingHead = `refs/remotes/${remoteName}/HEAD`
  const discovered = await git(folder, [...networkOptions, 'ls-remote', '--symref', '--', remoteName, 'HEAD'], 30_000)
  const remoteHead = discovered.ok ? /^ref: (refs\/heads\/[^\r\n\t]+)\tHEAD\r?$/m.exec(discovered.stdout)?.[1] : undefined
  let baseRef = trackingHead
  let warning: string | undefined = `Could not fetch the default branch for ${remoteName}. The session uses the local copy of the remote default branch.`
  if (remoteHead && (await git(folder, ['check-ref-format', remoteHead])).ok) {
    const trackingRef = `refs/remotes/${remoteName}/${branchName(remoteHead)}`
    const fetched = await git(folder, [...networkOptions, 'fetch', '--no-tags', '--no-recurse-submodules', '--no-write-fetch-head',
      '--', remoteName, `+${remoteHead}:${trackingRef}`], 60_000)
    baseRef = trackingRef
    if (fetched.ok) warning = undefined
  }
  let base = await git(folder, ['rev-parse', '--verify', `${baseRef}^{commit}`])
  if (!base.ok && warning && baseRef !== trackingHead) base = await git(folder, ['rev-parse', '--verify', `${trackingHead}^{commit}`])
  if (!base.ok) return { ok: false, error: `The default branch for ${remoteName} could not be fetched and its local copy is unavailable.` }
  const result = await createSessionWorktree(folder, short, { commit: base.stdout.trim(), branchLabel: workItemBranchLabel(item.id, item.title) })
  return result.ok && warning ? { ...result, warning } : result
}

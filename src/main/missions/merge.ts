import { isAbsolute } from 'node:path'
import type { MissionDiff, MissionMerge } from '../../shared/missions'
import { GitError, OID, runGit } from './gitCli'

export const DIFF_FILE_CHARS = 20_000
export const DIFF_TOTAL_CHARS = 200_000
export const DIFF_MAX_FILES = 100

export interface TaskRefs {
  repo: string
  base: string
  checkpoint: string
  branch: string
  taskId: string
}

const BRANCH = /^mission\/[a-z0-9-]{1,64}\/[a-z0-9-]{1,64}-[a-z0-9-]{1,64}$/i

function check(refs: TaskRefs) {
  if (!isAbsolute(refs.repo) || !OID.test(refs.base) || !OID.test(refs.checkpoint) || !BRANCH.test(refs.branch) ||
      !/^[a-z0-9-]{1,64}$/i.test(refs.taskId)) throw new Error('This task has no branch to inspect.')
}

async function verifyBranch(refs: TaskRefs) {
  let head: string
  try { head = (await runGit(refs.repo, ['rev-parse', '--verify', '--quiet', 'refs/heads/' + refs.branch + '^{commit}'])).trim() }
  catch { throw new Error('Branch ' + refs.branch + ' no longer exists in the project.') }
  if (head !== refs.checkpoint) throw new Error('Branch ' + refs.branch + ' moved since the reviewed checkpoint. Nothing was merged.')
}

const STATUS_WORD: Record<string, string> = { A: 'added', M: 'modified', D: 'deleted', T: 'type changed' }

/** Changes between the mission's base commit and the task checkpoint, with bounded per-file patches. */
export async function diffTask(refs: TaskRefs): Promise<MissionDiff> {
  check(refs)
  await verifyBranch(refs)
  const range = [refs.base, refs.checkpoint]
  const common = ['diff', '--no-ext-diff', '--no-textconv', '--no-color', '--no-renames']
  const stat = (await runGit(refs.repo, [...common, '--stat=100', ...range])).trim()
  const rows = (await runGit(refs.repo, [...common, '--name-status', '-z', ...range])).split('\0').filter(Boolean)
  const files: MissionDiff['files'] = []
  let used = 0
  let truncated = rows.length > DIFF_MAX_FILES * 2
  for (let i = 0; i + 1 < rows.length && files.length < DIFF_MAX_FILES; i += 2) {
    const [code, path] = [rows[i], rows[i + 1]]
    let patch = ''
    if (used < DIFF_TOTAL_CHARS) {
      patch = await runGit(refs.repo, [...common, '--unified=3', ...range, '--', path])
      if (patch.length > DIFF_FILE_CHARS) { patch = patch.slice(0, DIFF_FILE_CHARS) + '\n[diff truncated]'; truncated = true }
      used += patch.length
    } else truncated = true
    files.push({ path, status: STATUS_WORD[code[0]] ?? code, patch })
  }
  const current = (await runGit(refs.repo, ['rev-parse', '--abbrev-ref', 'HEAD']).catch(() => '')).trim()
  return { branch: refs.branch, target: current === 'HEAD' ? '' : current, base: refs.base, checkpoint: refs.checkpoint, stat, files, truncated }
}

let queue: Promise<unknown> = Promise.resolve()

/** Merges run one at a time so two clicks can never interleave inside one working tree. */
export function mergeTask(refs: TaskRefs): Promise<MissionMerge> {
  const run = queue.then(() => mergeNow(refs))
  queue = run.catch(() => {})
  return run
}

async function identity(repo: string): Promise<NodeJS.ProcessEnv> {
  const read = (key: string) => runGit(repo, ['config', '--get', key]).then(v => v.trim(), () => '')
  const [name, email] = await Promise.all([read('user.name'), read('user.email')])
  return name && email ? {} : {
    GIT_AUTHOR_NAME: name || 'Dawsha Missions', GIT_COMMITTER_NAME: name || 'Dawsha Missions',
    GIT_AUTHOR_EMAIL: email || 'missions@localhost', GIT_COMMITTER_EMAIL: email || 'missions@localhost'
  }
}

async function mergeNow(refs: TaskRefs): Promise<MissionMerge> {
  check(refs)
  const { repo, checkpoint, branch } = refs
  await verifyBranch(refs)
  const target = (await runGit(repo, ['rev-parse', '--abbrev-ref', 'HEAD'])).trim()
  if (!target || target === 'HEAD') throw new Error('The project is not on a branch. Check out the branch to merge into, then try again.')
  const pending = await runGit(repo, ['rev-parse', '-q', '--verify', 'MERGE_HEAD']).then(() => true, () => false)
  if (pending) throw new Error('Finish or abort the merge already in progress in this project first.')
  const merged = await runGit(repo, ['merge-base', '--is-ancestor', checkpoint, 'HEAD']).then(() => true, () => false)
  if (merged) return { branch, target, commit: (await runGit(repo, ['rev-parse', 'HEAD'])).trim() }
  const touched = (await runGit(repo, ['diff', '--name-only', '--no-renames', '-z', refs.base, checkpoint])).split('\0').filter(Boolean)
  const dirty = (await runGit(repo, ['status', '--porcelain', '-z', '--untracked-files=all', '--', ...touched])).split('\0').filter(Boolean)
  const staged = (await runGit(repo, ['diff', '--cached', '--name-only', '-z'])).split('\0').filter(Boolean)
  if (dirty.length || staged.length) {
    const names = [...new Set([...dirty.map(row => row.slice(3)), ...staged])].slice(0, 5).join(', ')
    throw new Error('Uncommitted changes in the project (' + names + '). Commit or stash them, then merge. Nothing was changed.')
  }
  try {
    await runGit(repo, ['merge', '--no-ff', '--no-edit', '-m', 'merge: mission task ' + refs.taskId + ' from ' + branch, checkpoint], await identity(repo))
  } catch (error) {
    const conflicts = await runGit(repo, ['diff', '--name-only', '--diff-filter=U', '-z']).then(v => v.split('\0').filter(Boolean), () => [])
    const started = await runGit(repo, ['rev-parse', '-q', '--verify', 'MERGE_HEAD']).then(() => true, () => false)
    const aborted = started && (await runGit(repo, ['merge', '--abort']).then(() => true, () => false))
    const why = conflicts.length ? 'Conflicts in ' + conflicts.slice(0, 5).join(', ') + '.' : (error instanceof GitError ? error.message : 'Git refused the merge.')
    throw new Error('Could not merge ' + branch + ' into ' + target + '. ' + why +
      (aborted ? ' The merge was aborted and your project is unchanged.' : started ? ' Run "git merge --abort" in the project to restore it.' : ' The merge did not start and your project is unchanged.'))
  }
  return { branch, target, commit: (await runGit(repo, ['rev-parse', 'HEAD'])).trim() }
}

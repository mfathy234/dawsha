import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { MissionEngine } from '../../src/main/missions/engine'
import { diffTask, mergeTask, type TaskRefs } from '../../src/main/missions/merge'
import { MissionStore } from '../../src/main/missions/store'
import { runVerification, sweepVerifyDirs } from '../../src/main/missions/verify'
import { canInspect, canMerge, mergeConfirmation, verifyCommands, verifyWord } from '../../src/renderer/missionBoard'
import { validatePlan, validVerifyCommand, type MissionView, type Plan } from '../../src/shared/missions'

const sha = 'a'.repeat(40)
const plan = (verifyCommand?: string): Plan => ({
  title: 'Verify', constraints: 'None', workers: [{ id: 'one', provider: 'claude' }, { id: 'two', provider: 'claude' }],
  bases: { '/repo': sha }, reserve: 10, retries: 1, parallel: 1, autonomy: 'continuous',
  tasks: [{ id: 'a', title: 'Update', milestone: 'One', repo: '/repo', paths: ['a.ts'], needs: [], tests: ['Inspect'], minutes: 1, quota: 1, verifyCommand }]
})
const limits = async () => ({ claude: { at: Date.now(), windows: [{ key: 'week', label: 'Week', percent: 1, resetsAt: null }] } })
const authorized = () => ({ instructions: 'Do work', model: '' })

describe('verification command validation', () => {
  it('accepts a short single-line command and rejects everything else', () => {
    expect(validVerifyCommand('npm test -- --run')).toBe(true)
    expect(validVerifyCommand('')).toBe(false)
    expect(validVerifyCommand('   ')).toBe(false)
    expect(validVerifyCommand('a\nb')).toBe(false)
    expect(validVerifyCommand('a\0b')).toBe(false)
    expect(validVerifyCommand('x'.repeat(301))).toBe(false)
    expect(validVerifyCommand('x'.repeat(300))).toBe(true)
    expect(validVerifyCommand(42)).toBe(false)
  })

  it('validates the command inside a plan', () => {
    expect(() => validatePlan(plan('npm test'))).not.toThrow()
    expect(() => validatePlan(plan())).not.toThrow()
    expect(() => validatePlan(plan('one\ntwo'))).toThrow()
    expect(() => validatePlan(plan(' '))).toThrow()
  })
})

describe('mission store persistence', () => {
  it('keeps verification and merge state, and reads old missions without them', () => {
    const store = new MissionStore(':memory:')
    const id = store.create(plan('npm test'))
    expect(store.list()[0].tasks[0]).toMatchObject({ verifyStatus: undefined, mergedAt: undefined })
    store.approve(id, 0)
    const claim = store.claim(id, { claude: { at: Date.now(), windows: [{ key: 'w', label: 'W', percent: 1, resetsAt: null }] } })!
    store.checkpoint(id, claim.token, 'b'.repeat(40))
    store.verification(id, claim.token, 'failed', 'boom')
    expect(store.list()[0].tasks[0]).toMatchObject({ verifyStatus: 'failed', verifyOutput: 'boom' })
    expect(store.read(id).progress[0].feedback).toContain('boom')
    store.finish(id, claim.token, 'failed', Date.now(), 'Verification command failed.')
    expect(store.list()[0].tasks[0].state).toBe('queued')
    expect(() => store.merged(id, 'a')).toThrow()
  })

  it('records the merge only for a finished task with a branch', () => {
    const store = new MissionStore(':memory:')
    const id = store.create(plan())
    store.approve(id, 0)
    const claim = store.claim(id, await0())!
    store.checkpoint(id, claim.token, 'b'.repeat(40))
    store.finish(id, claim.token, 'passed', Date.now(), 'saved', 'mission/m/a-t')
    const review = store.claim(id, await0())!
    store.finish(id, review.token, 'passed', Date.now(), 'ok')
    store.merged(id, 'a', 123)
    expect(store.list()[0].tasks[0].mergedAt).toBe(123)
    expect(store.list()[0].events[0].action).toContain('Merged a')
  })
})

function await0() {
  return { claude: { at: Date.now(), windows: [{ key: 'w', label: 'W', percent: 1, resetsAt: null }] } }
}

describe('engine verification gate', () => {
  const run = async (verify: (...args: never[]) => Promise<{ status: 'passed' | 'failed' | 'error'; output: string }>, command: string | null = 'npm test') => {
    const store = new MissionStore(':memory:')
    const id = store.create(plan(command ?? undefined))
    const seen: unknown[] = []
    const engine = new MissionEngine(store, '/tmp', limits, authorized, async job => {
      seen.push(job)
      return { outcome: 'passed', sha: job.phase === 'work' ? 'c'.repeat(40) : (job.checkpoint as string), summary: 'ok', branch: 'mission/m/a-t' }
    }, verify as never)
    return { store, id, engine, seen }
  }

  it('sends a passing checkpoint on to review', async () => {
    const { id, engine, store } = await run(async () => ({ status: 'passed', output: '' }))
    try {
      engine.command(id, 0, 'approve')
      await vi.waitFor(() => expect(engine.list()[0].status).toBe('complete'))
      expect(engine.list()[0].tasks[0]).toMatchObject({ state: 'done', verifyStatus: 'passed' })
    } finally { engine.close() }
    expect(store).toBeTruthy()
  })

  it('returns a failing checkpoint to the worker with the output as feedback', async () => {
    const { id, engine, seen } = await run(async () => ({ status: 'failed', output: 'expected 1 got 2' }))
    try {
      engine.command(id, 0, 'approve')
      await vi.waitFor(() => expect(seen.length).toBe(2))
      expect(seen[1]).toMatchObject({ phase: 'work', checkpoint: 'c'.repeat(40), feedback: expect.stringContaining('expected 1 got 2') })
    } finally { engine.close() }
  })

  it('pauses without judging when the gate cannot run', async () => {
    const { id, engine } = await run(async () => ({ status: 'error', output: 'no checkout' }))
    try {
      engine.command(id, 0, 'approve')
      await vi.waitFor(() => expect(engine.list()[0].status).toBe('paused'))
      expect(engine.list()[0].tasks[0]).toMatchObject({ state: 'queued', verifyStatus: 'error', attempts: 0 })
    } finally { engine.close() }
  })

  it('does not run a gate for tasks without a command', async () => {
    const verify = vi.fn()
    const { id, engine } = await run(verify as never, null)
    try {
      engine.command(id, 0, 'approve')
      await vi.waitFor(() => expect(engine.list()[0].status).toBe('complete'))
      expect(verify).not.toHaveBeenCalled()
    } finally { engine.close() }
  })
})

const read = (name: string) => readFileSync(join(repo, name), 'utf8').replace(/\r\n/g, '\n')
let dir: string
let repo: string
const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=Fixture', '-c', 'user.email=test@example.org', ...args],
  { cwd: repo, windowsHide: true, encoding: 'utf8' }).trim()

beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'dawsha-vm-'))
  repo = join(dir, 'project')
  execFileSync('git', ['init', '-q', '-b', 'main', repo], { windowsHide: true })
  git('config', 'core.autocrlf', 'false')
  writeFileSync(join(repo, 'text.txt'), 'before\n')
  writeFileSync(join(repo, 'other.txt'), 'other\n')
  git('add', '.')
  git('commit', '-qm', 'initial')
})
afterEach(() => rmSync(dir, { recursive: true, force: true }))

function missionBranch(edit: () => void): TaskRefs {
  const base = git('rev-parse', 'HEAD')
  const branch = 'mission/m1/a-t1'
  git('checkout', '-q', '-b', branch)
  edit()
  git('add', '.')
  git('commit', '-qm', 'feat: task')
  const checkpoint = git('rev-parse', 'HEAD')
  git('checkout', '-q', 'main')
  return { repo, base, checkpoint, branch, taskId: 'a' }
}

describe('verification gate execution', () => {
  const root = () => join(dir, 'profile')
  it('runs the command against the checkpoint and removes the worktree', async () => {
    const refs = missionBranch(() => writeFileSync(join(repo, 'text.txt'), 'after\n'))
    const passed = await runVerification({ repo, sha: refs.checkpoint, rootDir: root(), command: 'node -e "process.exit(require(\'fs\').readFileSync(\'text.txt\',\'utf8\').startsWith(\'after\')?0:1)"' })
    expect(passed.status).toBe('passed')
    const failed = await runVerification({ repo, sha: refs.base, rootDir: root(), command: 'node -e "console.log(\'nope\');process.exit(3)"' })
    expect(failed.status).toBe('failed')
    expect(failed.output).toContain('nope')
    expect(failed.output).toContain('code 3')
    expect(readdirSync(root())).toEqual([])
    expect(git('worktree', 'list', '--porcelain').match(/^worktree /gm)).toHaveLength(1)
  }, 30000)

  it('times out, caps output and rejects bad input', async () => {
    const timeout = await runVerification({ repo, sha: git('rev-parse', 'HEAD'), rootDir: root(), timeoutMs: 600, command: 'node -e "setTimeout(()=>{},20000)"' })
    expect(timeout).toMatchObject({ status: 'failed' })
    expect(timeout.output).toContain('Timed out')
    const big = await runVerification({ repo, sha: git('rev-parse', 'HEAD'), rootDir: root(), command: 'node -e "console.log(\'x\'.repeat(100000))"' })
    expect(big.status).toBe('passed')
    expect(big.output.length).toBeLessThan(17000)
    expect(big.output).toContain('truncated')
    expect((await runVerification({ repo, sha: 'nope', rootDir: root(), command: 'true' })).status).toBe('error')
    expect((await runVerification({ repo, sha: git('rev-parse', 'HEAD'), rootDir: root(), command: 'a\nb' })).status).toBe('error')
    expect((await runVerification({ repo, sha: 'f'.repeat(40), rootDir: root(), command: 'node -v' })).status).toBe('error')
  }, 30000)
})

describe('task branch diff and merge-back', () => {
  it('lists the changed files and bounded patches', async () => {
    const refs = missionBranch(() => writeFileSync(join(repo, 'text.txt'), 'after\n'))
    const diff = await diffTask(refs)
    expect(diff).toMatchObject({ branch: refs.branch, target: 'main', truncated: false })
    expect(diff.files).toHaveLength(1)
    expect(diff.files[0]).toMatchObject({ path: 'text.txt', status: 'modified' })
    expect(diff.files[0].patch).toContain('+after')
    expect(diff.stat).toContain('text.txt')
  })

  it('shortens very large patches', async () => {
    const refs = missionBranch(() => writeFileSync(join(repo, 'text.txt'), 'line\n'.repeat(20000)))
    const diff = await diffTask(refs)
    expect(diff.files[0].patch.length).toBeLessThan(21000)
    expect(diff.truncated).toBe(true)
  })

  it('refuses a branch that moved or a malformed reference', async () => {
    const refs = missionBranch(() => writeFileSync(join(repo, 'text.txt'), 'after\n'))
    await expect(diffTask({ ...refs, branch: 'main' })).rejects.toThrow()
    await expect(diffTask({ ...refs, checkpoint: refs.base })).rejects.toThrow(/moved/)
    await expect(mergeTask({ ...refs, repo: 'relative' })).rejects.toThrow()
  })

  it('merges cleanly with a merge commit on the current branch', async () => {
    const refs = missionBranch(() => writeFileSync(join(repo, 'text.txt'), 'after\n'))
    writeFileSync(join(repo, 'other.txt'), 'changed elsewhere\n')
    git('commit', '-qam', 'main moves on')
    const result = await mergeTask(refs)
    expect(result).toMatchObject({ branch: refs.branch, target: 'main' })
    expect(read('text.txt')).toBe('after\n')
    expect(git('rev-list', '--parents', '-n', '1', 'HEAD').split(' ')).toHaveLength(3)
    expect(git('status', '--porcelain')).toBe('')
    expect((await mergeTask(refs)).commit).toBe(result.commit)
  }, 30000)

  it('aborts on a conflict and leaves the project unchanged', async () => {
    const refs = missionBranch(() => writeFileSync(join(repo, 'text.txt'), 'task version\n'))
    writeFileSync(join(repo, 'text.txt'), 'main version\n')
    git('commit', '-qam', 'main edit')
    const head = git('rev-parse', 'HEAD')
    await expect(mergeTask(refs)).rejects.toThrow(/Conflicts in text\.txt.*unchanged/)
    expect(git('rev-parse', 'HEAD')).toBe(head)
    expect(git('status', '--porcelain')).toBe('')
    expect(existsSync(join(repo, '.git', 'MERGE_HEAD'))).toBe(false)
    expect(read('text.txt')).toBe('main version\n')
  }, 30000)

  it('refuses when touched files have uncommitted changes or HEAD is detached', async () => {
    const refs = missionBranch(() => writeFileSync(join(repo, 'text.txt'), 'after\n'))
    writeFileSync(join(repo, 'text.txt'), 'unsaved\n')
    await expect(mergeTask(refs)).rejects.toThrow(/Uncommitted changes.*text\.txt/)
    expect(read('text.txt')).toBe('unsaved\n')
    git('checkout', '-q', 'text.txt')
    git('checkout', '-q', '--detach')
    await expect(mergeTask(refs)).rejects.toThrow(/not on a branch/)
  }, 30000)
})

describe('mission board helpers', () => {
  const view = (task: Partial<MissionView['tasks'][number]>): MissionView => ({
    id: 'm', revision: 1, status: 'running', events: [], plan: plan('npm test'),
    tasks: [{ state: 'done', attempts: 1, active: false, orphaned: false, ...task }]
  })
  it('words verification and lists commands', () => {
    expect(verifyWord('failed')).toBe('Verification failed')
    expect(verifyWord(undefined)).toBe('')
    expect(verifyCommands(view({}))).toEqual([{ id: 'a', command: 'npm test' }])
  })
  it('offers inspect and merge only when it is safe', () => {
    expect(canInspect(view({}), 0)).toBe(false)
    expect(canInspect(view({ branch: 'b', checkpoint: sha }), 0)).toBe(true)
    expect(canMerge(view({ branch: 'b', checkpoint: sha }), 0)).toBe(true)
    expect(canMerge(view({ branch: 'b', checkpoint: sha, mergedAt: 1 }), 0)).toBe(false)
    expect(canMerge(view({ branch: 'b', checkpoint: sha, state: 'review' }), 0)).toBe(false)
  })
  it('names the branch and the target in the confirmation', () => {
    const text = mergeConfirmation('Update', 'mission/m/a-t', 'main')
    expect(text.body).toContain('mission/m/a-t')
    expect(text.body).toContain('main')
    expect(text.confirmLabel).toBe('Merge mission/m/a-t into main')
  })
})

describe('verification cleanup and recovery', () => {
  it('sweeps stale verify folders and leaves other folders alone', async () => {
    const root = join(dir, 'sweep')
    mkdirSync(join(root, 'verify-old', 'checkout'), { recursive: true })
    mkdirSync(join(root, 'job-keep'), { recursive: true })
    expect(await sweepVerifyDirs(root, [repo])).toBe(1)
    expect(readdirSync(root)).toEqual(['job-keep'])
    expect(await sweepVerifyDirs(join(dir, 'missing'))).toBe(0)
  })

  it('clears a pending verification when the task is recovered', () => {
    const store = new MissionStore(':memory:')
    const id = store.create(plan('npm test'))
    store.approve(id, 0)
    const claim = store.claim(id, await0())!
    store.checkpoint(id, claim.token, 'b'.repeat(40))
    store.verification(id, claim.token, 'pending', '')
    store.pause(id)
    store.recover(id, claim.token)
    expect(store.list()[0].tasks[0].verifyStatus).toBeUndefined()
  })

  it('does not suggest git merge --abort when no merge was started', async () => {
    const refs = missionBranch(() => writeFileSync(join(repo, 'text.txt'), 'task version\n'))
    writeFileSync(join(repo, 'text.txt'), 'main version\n')
    git('commit', '-qam', 'main edit')
    await expect(mergeTask(refs)).rejects.not.toThrow(/git merge --abort/)
  }, 30000)
})

import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, utimesSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { gitChanges, parseLog, parseStatus, repoRoot, resetGitCache, resolveInventoryPulls, writtenDuring } from '../../src/main/inventoryGit'
import { EMPTY_ACTIVITY, type FileTouch, type SessionActivity } from '../../src/shared/chatInventory'
import { mergeRuns, parseInventory } from '../../src/shared/inventoryParse'
import { mergeGitChanges } from '../../src/shared/inventoryReduce'
import { SCRATCH_LABEL, buildTouchTree } from '../../src/shared/inventoryTree'
import { shellSegments } from '../../src/shared/shellTouches'

const touch = (path: string, change: Partial<FileTouch> = {}): FileTouch => ({ path, reads: 1, edits: 0, created: false, added: 0, removed: 0, lastAt: 0, byHelper: false, viaShell: true, seenByGit: false, ...change })

describe('mergeGitChanges', () => {
  it('turns a file the log shows only read into an edit or a create, marked as seen by git', () => {
    const files = [touch('E:\\app\\src\\a.cs'), touch('E:\\app\\src\\b.cs')]
    const merged = mergeGitChanges(files, [{ path: 'e:/app/src/a.cs', kind: 'edit' }, { path: 'E:/app/src/b.cs', kind: 'create' }], 5)
    expect(merged.map((file) => [file.edits, file.created, file.seenByGit])).toEqual([[1, false, true], [1, true, true]])
  })

  it('adds a file the log never named', () => {
    const merged = mergeGitChanges([], [{ path: 'E:/app/Migrations/0001_Add.cs', kind: 'create' }], 9)
    expect(merged).toEqual([{ path: 'E:/app/Migrations/0001_Add.cs', reads: 0, edits: 1, created: true, added: 0, removed: 0, lastAt: 9, byHelper: false, viaShell: false, seenByGit: true }])
  })

  it('keeps the log marks of a file the log shows edited, and only learns it was created', () => {
    const edited = touch('E:/app/new.cs', { reads: 0, edits: 1, viaShell: true })
    const merged = mergeGitChanges([edited], [{ path: 'E:/app/new.cs', kind: 'create' }], 1)
    expect(merged[0]).toMatchObject({ edits: 1, created: true, seenByGit: false })
  })
})

describe('session activity', () => {
  const T = (minute: number): string => new Date(Date.UTC(2026, 11, 1, 16, minute)).toISOString()
  const bash = (minute: number, id: string, command: string) => ({ type: 'assistant', timestamp: T(minute), cwd: 'E:\\Mail', message: { content: [{ type: 'tool_use', id, name: 'Bash', input: { command } }] } })
  const lines = (...records: unknown[]): string => records.map((record) => JSON.stringify(record)).join('\n') + '\n'

  it('records the start, every git commit with its folder, and the folders commands ran in', () => {
    const { activity } = parseInventory('claude', lines(
      bash(1, 'b1', 'cd /e/Mail/Designer && python fix.py'),
      bash(5, 'b2', "cd /e/Mail/Designer && git add -A && git commit -q -m 'fix'"),
      bash(9, 'b3', 'ls')
    ))
    expect(activity.startedAt).toBe(Date.parse(T(1)))
    expect(activity.commits).toEqual([{ at: Date.parse(T(5)), cwd: 'E:/Mail/Designer', sha: '' }])
    expect(activity.folders).toEqual(['E:/Mail/Designer', 'E:/Mail'])
  })

  const result = (minute: number, id: string, value: Record<string, unknown>, isError = false) => ({
    type: 'user',
    timestamp: T(minute),
    cwd: 'E:\\Mail',
    toolUseResult: value,
    message: { content: [{ type: 'tool_result', tool_use_id: id, is_error: isError, content: 'out' }] }
  })

  it('takes the sha Claude Code recorded for a commit, and drops a commit that failed', () => {
    const { activity } = parseInventory('claude', lines(
      bash(1, 'c1', "git commit -m 'one'"),
      result(2, 'c1', { stdout: '', gitOperation: { commit: { sha: '356b0316', kind: 'committed' } } }),
      bash(3, 'c2', "git commit -m 'two'"),
      result(4, 'c2', { stdout: 'nothing to commit' }, true),
      bash(5, 'c3', 'git cherry-pick abc'),
      result(6, 'c3', { stdout: '', gitOperation: { commit: { sha: '7b1021ff', kind: 'cherry-picked' } } })
    ))
    expect(activity.commits).toEqual([
      { at: Date.parse(T(1)), cwd: 'E:/Mail', sha: '356b0316' },
      { at: Date.parse(T(5)), cwd: 'E:/Mail', sha: '7b1021ff' }
    ])
  })

  it('records when each command ran: to its result, a background one to its notification, one with no result still open', () => {
    const notify = (minute: number, task: string) => ({ type: 'user', timestamp: T(minute), message: { content: `<task-notification><task-id>${task}</task-id><status>completed</status></task-notification>` } })
    const { activity } = parseInventory('claude', lines(
      bash(1, 'a', 'python fix.py'),
      result(2, 'a', { stdout: '' }),
      bash(10, 'b', 'dotnet watch'),
      result(10, 'b', { stdout: '', backgroundTaskId: 'bg1' }),
      notify(20, 'bg1'),
      bash(30, 'c', 'npm run gen')
    ))
    expect(activity.runs).toEqual([
      { from: Date.parse(T(1)), to: Date.parse(T(2)) },
      { from: Date.parse(T(10)), to: Date.parse(T(20)) },
      { from: Date.parse(T(30)), to: 0 }
    ])
  })

  it('merges overlapping command windows, an open one running to now', () => {
    expect(mergeRuns([{ from: 5, to: 9 }, { from: 1, to: 3 }, { from: 2, to: 4 }, { from: 8, to: 0 }])).toEqual([{ from: 1, to: 4 }, { from: 5, to: 0 }])
  })

  it('counts a file written while a command ran, give or take two seconds, and not one written between commands', () => {
    const runs = [{ from: 10_000, to: 20_000 }, { from: 60_000, to: 0 }]
    expect(writtenDuring(21_000, runs, 100_000)).toBe(true)
    expect(writtenDuring(40_000, runs, 100_000)).toBe(false)
    expect(writtenDuring(90_000, runs, 100_000)).toBe(true)
  })

  it('times a Codex command by its duration, or from the record before it', () => {
    const codex = (minute: number, item: Record<string, unknown>) => ({ type: 'event_msg', timestamp: T(minute), payload: { type: 'item_completed', item } })
    const { activity } = parseInventory('codex', lines(
      { type: 'session_meta', timestamp: T(0), payload: { cwd: '/home/me/app' } },
      codex(5, { type: 'CommandExecution', id: 'x', command: ['bash', '-lc', 'make'], cwd: '/home/me/app', exit_code: 0, status: 'completed', duration_ms: 60_000 }),
      codex(9, { type: 'CommandExecution', id: 'y', command: ['bash', '-lc', 'make gen'], cwd: '/home/me/app', exit_code: 0, status: 'completed' })
    ))
    expect(activity.runs).toEqual([
      { from: Date.parse(T(4)), to: Date.parse(T(9)) }
    ])
  })

  it('splits a line into commands with the folder each ran in', () => {
    expect(shellSegments('cd /e/x && git commit -m hi; ls', 'bash', 'E:\\y')).toEqual([
      { cwd: 'E:/y', words: ['cd', '/e/x'] },
      { cwd: 'E:/x', words: ['git', 'commit', '-m', 'hi'] },
      { cwd: 'E:/x', words: ['ls'] }
    ])
  })
})

describe('scratchpad files', () => {
  it('sit under their own folder in the tree, by their path inside the scratchpad', () => {
    const scratch = 'C:\\Users\\me\\AppData\\Local\\Temp\\claude\\d142\\9945ab6f-a8b5-4441-ad28-6052c69a1f55\\scratchpad\\fix.py'
    const tree = buildTouchTree([touch(scratch, { reads: 0, edits: 1, viaShell: false })], 'E:\\Mail')
    expect(tree.map((node) => node.name)).toEqual([SCRATCH_LABEL])
    expect(tree[0].children.map((node) => node.name)).toEqual(['fix.py'])
  })
})

describe('git output', () => {
  it('reads porcelain status: untracked and added are created, deleted is left out, a rename takes its new path', () => {
    expect(parseStatus(' M src/a.cs\0?? src/new.cs\0A  docs/x.md\0 D gone.cs\0R  b.cs\0old.cs\0')).toEqual([
      { path: 'src/a.cs', kind: 'edit' },
      { path: 'src/new.cs', kind: 'create' },
      { path: 'docs/x.md', kind: 'create' },
      { path: 'b.cs', kind: 'create' }
    ])
  })

  it('reads a log with name-status', () => {
    expect(parseLog('\x1e1764600000\n\nM\tsrc/a.cs\nA\tMigrations/1_Add.cs\nD\tgone.cs\n')).toEqual([
      { at: 1764600000000, changes: [{ path: 'src/a.cs', kind: 'edit' }, { path: 'Migrations/1_Add.cs', kind: 'create' }] }
    ])
  })
})

describe('gitChanges on a real repo', () => {
  let root = ''
  const run = (...args: string[]): string => execFileSync('git', ['-C', root, ...args], { encoding: 'utf8' })
  /** A commit made an hour ago: work from before the session, which must not count. */
  const commitEarlier = (message: string): void => {
    const date = new Date(Date.now() - 3_600_000).toISOString()
    execFileSync('git', ['-C', root, 'commit', '-q', '-m', message], { encoding: 'utf8', env: { ...process.env, GIT_AUTHOR_DATE: date, GIT_COMMITTER_DATE: date } })
  }

  beforeEach(() => {
    resetGitCache()
    root = mkdtempSync(join(tmpdir(), 'dawsha-git-'))
    run('init', '-q')
    run('config', 'user.email', 'test@example.com')
    run('config', 'user.name', 'Test')
    mkdirSync(join(root, 'src'))
    writeFileSync(join(root, 'src', 'old.cs'), 'old\n')
    writeFileSync(join(root, 'src', 'kept.cs'), 'kept\n')
    run('add', '-A')
    commitEarlier('base')
  })

  afterEach(() => {
    rmSync(root, { recursive: true, force: true })
  })

  it('finds the repo a folder is in', async () => {
    expect(await repoRoot(join(root, 'src'))).toBe(root)
  })

  it('resolves numeric PR output using the command cwd remote without modifying the parsed inventory', async () => {
    run('remote', 'add', 'origin', 'https://Acme@dev.azure.com/Acme/My%20Project/_git/Platforms')
    const log = [
      { type: 'assistant', cwd: root, message: { content: [{ type: 'tool_use', id: 'c', name: 'Bash', input: { command: 'az repos pr create --query pullRequestId -o tsv' } }] } },
      { type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: 'c', content: '77' }] } }
    ].map(r => JSON.stringify(r)).join('\n')
    const inventory = parseInventory('claude', log)
    expect(inventory.pulls).toEqual([])
    expect((await resolveInventoryPulls(inventory)).map(p => [p.url, p.state])).toEqual([['https://dev.azure.com/Acme/My%20Project/_git/Platforms/pullrequest/77', 'opened']])
    expect(inventory.pulls).toEqual([])
  })

  it('resolves gh bare numbers from a remote, but skips a repository with no remote', async () => {
    const log = [
      { type: 'session_meta', payload: { cwd: root } },
      { type: 'response_item', payload: { type: 'function_call', call_id: 'm', name: 'exec_command', arguments: JSON.stringify({ cmd: 'gh pr merge 58 --squash' }) } },
      { type: 'response_item', payload: { type: 'function_call_output', call_id: 'm', output: 'Process exited with code 0\nFinal output:\n' } }
    ].map(r => JSON.stringify(r)).join('\n')
    const inventory = parseInventory('codex', log)
    expect(await resolveInventoryPulls(inventory)).toEqual([])
    run('remote', 'add', 'origin', 'git@github.com:acme/app.git')
    resetGitCache()
    expect((await resolveInventoryPulls(inventory))[0]).toMatchObject({ url: 'https://github.com/acme/app/pull/58', state: 'merged' })
  })

  it.each(['claude', 'codex'] as const)('uses the effective PR command folder rather than the session folder for %s', async agent => {
    run('remote', 'add', 'origin', 'https://dev.azure.com/Acme/Proj/_git/Platforms')
    const other = join(root, 'other')
    mkdirSync(other)
    run('-C', 'other', 'init', '-q')
    run('-C', 'other', 'remote', 'add', 'origin', 'https://github.com/acme/app.git')
    const records = agent === 'claude' ? [
      { type: 'assistant', cwd: root, message: { content: [{ type: 'tool_use', id: 'm', name: 'Bash', input: { command: 'cd other && gh pr merge 58 --squash' } }] } },
      { type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: 'm', content: '' }] } }
    ] : [
      { type: 'session_meta', payload: { cwd: root } },
      { type: 'response_item', payload: { type: 'function_call', call_id: 'm', name: 'exec_command', arguments: JSON.stringify({ cmd: 'gh pr merge 58 --squash', workdir: other }) } },
      { type: 'response_item', payload: { type: 'function_call_output', call_id: 'm', output: '' } }
    ]
    expect((await resolveInventoryPulls(parseInventory(agent, records.map(r => JSON.stringify(r)).join('\n'))))[0]).toMatchObject({ url: 'https://github.com/acme/app/pull/58', state: 'merged' })
  })

  it('does not merge a same-number PR from a prompt in another GitHub repository', async () => {
    run('remote', 'add', 'origin', 'https://github.com/acme/current.git')
    const records = [
      { type: 'user', cwd: root, message: { content: 'Related https://github.com/acme/other/pull/58' } },
      { type: 'assistant', cwd: root, message: { content: [{ type: 'tool_use', id: 'm', name: 'Bash', input: { command: 'gh pr merge 58 --squash' } }] } },
      { type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: 'm', content: '' }] } }
    ]
    const inventory = parseInventory('claude', records.map(r => JSON.stringify(r)).join('\n'))
    expect(inventory.pulls[0].state).toBe('seen')
    const pulls = await resolveInventoryPulls(inventory)
    expect(pulls.find(p => p.repo === 'acme/other')?.state).toBe('seen')
    expect(pulls.find(p => p.repo === 'acme/current')?.state).toBe('merged')
  })

  it('defers an Azure number to the cwd remote when the command omits the organization', async () => {
    run('remote', 'add', 'origin', 'https://dev.azure.com/Current/Proj/_git/Platforms')
    const records = [
      { type: 'user', cwd: root, message: { content: 'Related https://dev.azure.com/Other/Proj/_git/Platforms/pullrequest/58' } },
      { type: 'assistant', cwd: root, message: { content: [{ type: 'tool_use', id: 'm', name: 'Bash', input: { command: 'az repos pr update --id 58 --status completed' } }] } },
      { type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: 'm', content: '' }] } }
    ]
    const inventory = parseInventory('claude', records.map(r => JSON.stringify(r)).join('\n'))
    expect(inventory.pulls[0].state).toBe('seen')
    const pulls = await resolveInventoryPulls(inventory)
    expect(pulls.find(p => p.url.includes('/Other/'))?.state).toBe('seen')
    expect(pulls.find(p => p.url.includes('/Current/'))?.state).toBe('merged')
  })

  it('reports what a session committed and what its commands wrote, but not work written between commands', async () => {
    const startedAt = Date.now() - 60_000
    // Changed while no command of the session ran: the person's or another tool's work.
    writeFileSync(join(root, 'src', 'kept.cs'), 'edited earlier\n')
    utimesSync(join(root, 'src', 'kept.cs'), new Date(startedAt + 10_000), new Date(startedAt + 10_000))
    // The session's own work: one file committed, one created by a generator and left uncommitted.
    writeFileSync(join(root, 'src', 'old.cs'), 'changed by a script\n')
    run('add', 'src/old.cs')
    run('commit', '-q', '-m', 'session fix')
    const committedAt = Date.now()
    writeFileSync(join(root, 'src', 'Migration.cs'), 'generated\n')
    const runs = [{ from: startedAt, to: startedAt + 5_000 }, { from: committedAt - 1_000, to: 0 }]
    const activity: SessionActivity = { startedAt, commits: [{ at: committedAt, cwd: root, sha: '' }], runs, folders: [root] }
    const result = await gitChanges(activity, [])
    const slash = (path: string): string => path.replace(/\\/g, '/')
    expect(result.changes).toEqual([
      { path: slash(join(root, 'src', 'Migration.cs')), kind: 'create' },
      { path: slash(join(root, 'src', 'old.cs')), kind: 'edit' }
    ])
    expect(result.signature).not.toBe('')
  })

  it('names a commit by its sha, however long after the command git dated it', async () => {
    writeFileSync(join(root, 'src', 'old.cs'), 'changed by a script\n')
    run('add', 'src/old.cs')
    commitEarlier('session fix, dated an hour back')
    const sha = run('rev-parse', '--short', 'HEAD').trim()
    const activity: SessionActivity = { startedAt: Date.now() - 1_000, commits: [{ at: Date.now(), cwd: root, sha }], runs: [], folders: [root] }
    const slash = (path: string): string => path.replace(/\\/g, '/')
    expect((await gitChanges(activity, [])).changes).toEqual([{ path: slash(join(root, 'src', 'old.cs')), kind: 'edit' }])
  })

  it('reports nothing for a session with no start time or no repo', async () => {
    expect((await gitChanges(EMPTY_ACTIVITY, [])).changes).toEqual([])
    expect((await gitChanges({ startedAt: Date.now(), commits: [], runs: [{ from: 0, to: 0 }], folders: [tmpdir()] }, [])).changes).toEqual([])
  })
})

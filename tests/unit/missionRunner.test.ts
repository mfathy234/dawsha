import { execFileSync } from 'node:child_process'
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { randomUUID } from 'node:crypto'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { runMissionTask, type MissionRun } from '../../src/main/missions/runner'
import { workerArgs, workerEnvironment, QuotaError } from '../../src/main/missions/provider'

let dir:string
let repo:string
let job:MissionRun
const git = (...args:string[]) => execFileSync('git',args,{cwd:repo,windowsHide:true,encoding:'utf8'}).trim()
const edit = (path='text.txt',content='after') => JSON.stringify({files:[{path,content}]})
beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(),'dawsha-mission-'))
  repo = join(dir,'project')
  mkdirSync(repo)
  git('init','-q')
  writeFileSync(join(repo,'text.txt'),'before')
  git('add','text.txt')
  git('-c','user.name=Fixture','-c','user.email=test@example.org','commit','-qm','initial')
  job = {
    rootDir:join(dir,'profile'),missionId:randomUUID(),token:randomUUID(),
    task:{id:'a',milestone:'first',title:'Update',repo,paths:['text.txt'],tests:['Check text'],needs:[],minutes:15,quota:5},
    worker:{id:'dev',provider:'codex'},instructions:'Be helpful.',phase:'work',
    constraints:'No other changes.',base:git('rev-parse','HEAD'),dependencies:[],signal:new AbortController().signal
  }
})
afterEach(() => rmSync(dir,{recursive:true,force:true}))

it('uses the same portable account homes as quota detection', () => {
  vi.stubEnv('DAWSHA_CODEX_HOME',dir)
  vi.stubEnv('DAWSHA_CLAUDE_HOME',dir)
  try {
    expect(workerEnvironment()).toMatchObject({CODEX_HOME:dir,CLAUDE_CONFIG_DIR:dir})
  } finally { vi.unstubAllEnvs() }
})

it('reviews the full change after the worker has revised an earlier checkpoint', async () => {
  const initial = await runMissionTask(job,async () => edit())
  const revised = await runMissionTask({...job, token:randomUUID(), checkpoint:initial.sha, feedback:'Check item 2'},async prompt => {
    expect(prompt).toContain('Check item 2')
    return edit('text.txt','fixed')
  })
  expect(revised.outcome).toBe('passed')
  const review = await runMissionTask({...job,phase:'review',checkpoint:revised.sha},async prompt => {
    expect(prompt).toContain('"content":"before"')
    expect(prompt).toContain('"content":"fixed"')
    return '{"passed":true,"checks":[true]}'
  })
  expect(review.outcome).toBe('passed')
},30000)

it('preserves the original checkout, independently reviews a checkpoint and builds on it', async () => {
  writeFileSync(join(repo,'text.txt'),'unsaved')
  const result = await runMissionTask(job,async prompt => {
    expect(prompt).toContain('before')
    expect(prompt).not.toContain('unsaved')
    return edit()
  })
  expect(result.outcome).toBe('passed')
  expect(git('show',result.branch+':text.txt')).toBe('after')
  expect(git('rev-parse','HEAD')).toBe(job.base)
  expect(git('status','--porcelain')).toBe('M text.txt')
  const review = await runMissionTask({...job,phase:'review',checkpoint:result.sha},async prompt => {
    expect(prompt).toContain('after')
    expect(prompt).toContain('before')
    return JSON.stringify({passed:true,checks:[true]})
  })
  expect(review.outcome).toBe('passed')
  const next = await runMissionTask({...job,token:randomUUID(),dependencies:[result.sha!]},async prompt => {
    expect(prompt).toContain('after')
    return edit('text.txt','final')
  })
  expect(next.outcome).toBe('passed')
  expect(git('show',next.sha+':text.txt')).toBe('final')
  expect(git('worktree','list','--porcelain').split('worktree ')).toHaveLength(2)
},30000)
it('rejects extra paths, secrets, cancellation and an incomplete review', async () => {
  for (const answer of [edit('../other'),edit('other'),edit('text.txt','password=private'),edit('text.txt','before')]) {
    expect((await runMissionTask(job,async () => answer)).outcome).toBe('failed')
  }
  const controller = new AbortController()
  controller.abort()
  const provider = vi.fn()
  await expect(runMissionTask({...job,signal:controller.signal},provider)).resolves.toMatchObject({outcome:'failed'})
  expect(provider).not.toHaveBeenCalled()
  const created = await runMissionTask(job, async () => edit())
  const result = await runMissionTask({...job,phase:'review',checkpoint:created.sha}, async () => '{"passed":true}')
  expect(result.outcome).toBe('failed')
},30000)
it('restricts workers and keeps the task prompt off the command line', () => {
  expect(workerArgs(job.worker)).toEqual(expect.arrayContaining(['--ignore-user-config','--ephemeral','read-only','shell_tool']))
  expect(workerArgs({provider:'claude',id:'x'})).toEqual(expect.arrayContaining(['--safe-mode','--tools','','--strict-mcp-config']))
  expect(workerArgs({provider:'claude',id:'x',model:'sonnet'})).toContain('sonnet')
  expect(()=>workerArgs({...job.worker,model:'--unsafe'})).toThrow()
  expect(workerEnvironment()).not.toHaveProperty('OPENAI_API_KEY')
  expect(workerEnvironment()).not.toHaveProperty('ANTHROPIC_API_KEY')
})
it('combines disjoint task checkpoints in an isolated index', async () => {
  const first = await runMissionTask(job, async () => edit())
  const other = {...job,token:randomUUID(),task:{...job.task,paths:['src/other.txt']}}
  const second = await runMissionTask(other, async () => edit('src/other.txt','new'))
  const joined = await runMissionTask({
    ...job,token:randomUUID(),dependencies:[first.sha!,second.sha!],
    task:{...job.task,paths:['text.txt','src/other.txt']}
  }, async prompt => {
    expect(prompt).toContain('after')
    expect(prompt).toContain('"content":"new"')
    return edit('src/other.txt','combined')
  })
  expect(joined.outcome).toBe('passed')
  expect(git('show',joined.sha+':text.txt')).toBe('after')
  expect(git('show',joined.sha+':src/other.txt')).toBe('combined')
},30000)
it('withholds sensitive inputs, identifies exhausted providers and cancels in-flight replies',async () => {
  const provider = vi.fn()
  const invalid = {...job,task:{...job.task,paths:['.env']}}
  expect((await runMissionTask(invalid,provider)).outcome).toBe('failed')
  expect(provider).not.toHaveBeenCalled()
  expect((await runMissionTask(job,async () => { throw new QuotaError() })).outcome).toBe('quota')
  const controller = new AbortController()
  const result = await runMissionTask({...job,signal:controller.signal},async () => {
    controller.abort()
    return edit()
  })
  expect(result.outcome).toBe('failed')
  expect(git('branch','--list','mission/*')).toBe('')
},30000)
it('rejects changes that would replace a directory or descend through a file',async () => {
  const invalid = {...job,task:{...job.task,paths:['text.txt/other']}}
  const result = await runMissionTask(invalid, async ()=>edit('text.txt/other','oops'))
  expect(result.outcome).toBe('failed')
  expect(git('branch','--list','mission/*')).toBe('')
})

it('edits a CRLF file without rewriting every line, and an unreachable reviewer is not a rejection', async () => {
  writeFileSync(join(repo,'crlf.txt'),'one\r\ntwo\r\nthree\r\n')
  git('-c','core.autocrlf=false','add','crlf.txt')
  git('-c','user.name=Fixture','-c','user.email=test@example.org','commit','-qm','crlf')
  const crlfJob = {...job,base:git('rev-parse','HEAD'),task:{...job.task,paths:['crlf.txt']}}
  const result = await runMissionTask(crlfJob,async () => edit('crlf.txt','one\nTWO\nthree\n'))
  expect(result.outcome).toBe('passed')
  const changed = git('diff','--numstat',crlfJob.base,result.sha!)
  expect(changed).toMatch(/^1\t1\tcrlf\.txt$/)
  expect(git('cat-file','-p',result.sha+':crlf.txt')).toContain('TWO\r\n')
  const review = await runMissionTask({...crlfJob,token:randomUUID(),phase:'review',checkpoint:result.sha},async () => { throw new Error('spawn claude ENOENT') })
  expect(review.outcome).toBe('unavailable')
  const garbled = await runMissionTask({...crlfJob,token:randomUUID(),phase:'review',checkpoint:result.sha},async () => 'not json')
  expect(garbled.outcome).toBe('unavailable')
  const rejected = await runMissionTask({...crlfJob,token:randomUUID(),phase:'review',checkpoint:result.sha},async () => '{"passed":false,"checks":[false]}')
  expect(rejected.outcome).toBe('failed')
},30000)

it('refuses a task whose prompt is past the size cap, with a clear message', async () => {
  const provider = vi.fn(async () => edit())
  const result = await runMissionTask({...job,feedback:'x'.repeat(1_600_000)},provider)
  expect(result.outcome).toBe('failed')
  expect(result.summary).toContain('too large')
  expect(provider).not.toHaveBeenCalled()
},30000)

import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, beforeEach, describe, expect, it, vi } from 'vitest'
import type { CliRequest } from '../../src/shared/cli'
import { MISSION_DOCUMENT_CHARS } from '../../src/shared/missionLimits'
import type { Plan } from '../../src/shared/missions'
import { MissionAgentBridge } from '../../src/main/missions/agentBridge'
import { MissionStore } from '../../src/main/missions/store'
import { PaneRegistry } from '../../src/main/paneRegistry'
import { CliRunner } from '../../src/main/cliRunner'

vi.mock('electron', () => ({ app: { getVersion: () => '0' }, ipcMain: { on: () => undefined } }))

const base = realpathSync.native(mkdtempSync(join(tmpdir(), 'dawsha-mission-agent-')))
const repo = join(base, 'repo')
const other = join(base, 'other')
const sub = join(repo, 'src')
for (const dir of [repo, other, sub]) mkdirSync(dir, { recursive: true })

const hooks = vi.hoisted(() => ({ onInventory: () => undefined as void }))
vi.mock('../../src/main/gitCommit', () => ({
  repoRoot: async (folder: string) => folder.includes('other') ? other : folder.includes('repo') ? repo : null
}))
vi.mock('../../src/main/missions/inventory', () => ({
  readInventory: async () => { hooks.onInventory(); return { root: repo, head: 'a'.repeat(40), files: ['src/a.ts'] } }
}))

afterAll(() => rmSync(base, { recursive: true, force: true }))

const document = '# Greeting\n\n- Change the greeting in `src/a.ts`\n'

function plan(root: string, title: string, extra: Partial<Plan> = {}): Plan {
  return {
    title, constraints: 'Offline', parallel: 1, autonomy: 'step', reserve: 10, retries: 0,
    bases: { [root]: 'a'.repeat(40) },
    workers: [{ id: 'claude-implementer', provider: 'claude' }, { id: 'claude-reviewer', provider: 'claude' }],
    tasks: [
      { id: 't1', title: 'First', repo: root, paths: ['src/a.ts'], tests: ['ok'], needs: [], milestone: 'One', quota: 5, minutes: 10 },
      { id: 't2', title: 'Second', repo: root, paths: ['src/b.ts'], tests: ['ok'], needs: ['t1'], milestone: 'One', quota: 5, minutes: 10 }
    ],
    ...extra
  }
}

let store: MissionStore
let panes: PaneRegistry
let access: boolean | undefined
let bridge: MissionAgentBridge
let token: string
const projects = [{ id: 'p', name: 'Repo', folder: repo }, { id: 'o', name: 'Other', folder: other }]

function pane(paneId: string, cwd: string, agent: 'claude' | 'codex' | 'shell' = 'claude'): { id: string; token: string } {
  return { id: paneId, token: panes.environment({ paneId, ptyId: paneId, agent, cwd }).DAWSHA_PANE_TOKEN }
}

async function call(args: string[], credentials?: CliRequest['pane']) {
  const reply = await bridge.handle({ args: ['missions', ...args], cwd: other, pane: credentials ?? { id: 'one', token } })
  return { reply, body: JSON.parse(reply.out) }
}

beforeEach(() => {
  hooks.onInventory = () => undefined
  store = new MissionStore(':memory:')
  panes = new PaneRegistry()
  access = true
  bridge = new MissionAgentBridge({
    panes,
    settings: () => ({ projects, missionAgentAccess: access }) as never,
    missions: () => ({ store, engine: { list: () => store.list() } })
  })
  token = pane('one', sub).token
})

describe('mission agent access', () => {
  it('is off unless the setting is exactly true', async () => {
    for (const value of [undefined, false]) {
      access = value
      for (const args of [['list'], ['status', 'x'], ['draft', document]]) {
        expect((await call(args)).body.error.code).toBe('missions_access_off')
      }
    }
    expect(store.list()).toHaveLength(0)
  })

  it('requires a live agent pane secret', async () => {
    expect((await call(['list'], { id: 'one', token: 'wrong' })).body.error.code).toBe('unauthorized')
    expect((await call(['list'], pane('sh', repo, 'shell'))).body.error.code).toBe('unauthorized')
  })

  it('refuses panes outside a registered repository', async () => {
    expect((await call(['list'], pane('out', base))).body.error.code).toBe('no_project')
  })

  it('has no other commands and takes no extra arguments', async () => {
    for (const args of [['approve', 'x'], ['list', repo], ['status'], ['draft'], ['draft', document, 'p'], []]) {
      expect((await call(args)).body.error.code).toBe('bad_request')
    }
  })

  it('lists and reads only missions wholly in the pane repository', async () => {
    const mine = store.create(plan(repo, 'Mine'))
    const theirs = store.create(plan(other, 'Theirs'))
    const mixed = plan(repo, 'Mixed')
    const multi = store.create({ ...mixed, tasks: [mixed.tasks[0], { ...mixed.tasks[1], repo: other }] })
    const list = await call(['list'])
    expect(list.body.result.map((m: { id: string }) => m.id)).toEqual([mine])
    expect(list.reply.out).not.toContain(repo.replaceAll('\\', '\\\\'))
    for (const id of [theirs, multi, 'nope']) expect((await call(['status', id])).body.error.code).toBe('not_found')
    const status = (await call(['status', mine])).body.result
    expect(status.tasks).toEqual([
      expect.objectContaining({ id: 't1', state: 'queued', blocked: 'Waiting for approval in Dawsha.' }),
      expect.objectContaining({ id: 't2', blocked: 'Waiting for t1.' })
    ])
  })

  it('never returns worker output, secrets or absolute paths', async () => {
    const id = store.create(plan(repo, 'Use password=hunter22 in C:\\Users\\someone\\x'))
    const view = store.list()[0]
    bridge = new MissionAgentBridge({
      panes, settings: () => ({ projects, missionAgentAccess: true }) as never,
      missions: () => ({ store, engine: { list: () => [{ ...view, tasks: view.tasks.map(t => ({ ...t, summary: 'RAW OUTPUT', branch: 'b' })) }] } })
    })
    const { reply } = await call(['status', id])
    expect(reply.ok).toBe(true)
    expect(reply.out).not.toMatch(/RAW OUTPUT|hunter22|someone/)
  })

  it('creates a new unapproved draft in the pane repository only', async () => {
    const result = await call(['draft', document])
    expect(result.body.ok).toBe(true)
    const [mission] = store.list()
    expect(mission.id).toBe(result.body.result.id)
    expect(mission.status).toBe('draft')
    expect(mission.plan.tasks.map(t => t.repo)).toEqual([repo])
    expect(mission.plan.autonomy).toBe('step')
    expect(mission.plan.allowSwitch).toBe(false)
    expect(mission.plan.workers.map(w => w.id)).toEqual(['claude-implementer', 'claude-reviewer'])
  })

  it('uses Codex workers for a Codex pane', async () => {
    await call(['draft', document], pane('cx', repo, 'codex'))
    expect(store.list()[0].plan.workers.map(w => w.id)).toEqual(['codex-implementer', 'codex-reviewer'])
  })

  it('drafts the whole native Rust port plan and rejects a document one character over the limit', async () => {
    const plan = readFileSync('tests/fixtures/missions/native-rust-port.md', 'utf8') + '\n## Files\n\n- `src/a.ts`\n'
    const result = await call(['draft', plan])
    expect(result.body.ok).toBe(true)
    const [mission] = store.list()
    expect(result.body.result.tasks).toBe(mission.plan.tasks.length)
    expect(mission.plan.tasks.length).toBeGreaterThan(15)
    expect(mission.plan.title).toBe('Dawsha in native Rust')
    expect(mission.plan.constraints.length).toBeGreaterThan(2000)
    const over = await call(['draft', 'x'.repeat(MISSION_DOCUMENT_CHARS + 1)], pane('over', repo))
    expect(over.body.error).toMatchObject({ code: 'bad_request', message: expect.stringContaining('64,000 characters') })
    expect(store.list()).toHaveLength(1)
  })

  it('rejects oversized, malformed, secret and incomplete documents', async () => {
    const documents = ['', '   ', 'x'.repeat(64001), '€'.repeat(42667), 'a\0b', 'a\u001b[31m', 'a\u202eb',
      '- set api_key=abcdef123456 in `src/a.ts`', '- Do something with no file']
    for (const [i, text] of documents.entries()) {
      const result = await call(['draft', text], pane('p' + i, repo))
      expect(result.body.error.code).toBe('bad_request')
    }
    expect(store.list()).toHaveLength(0)
  })

  it('stores nothing when access is revoked or the pane closes while planning', async () => {
    hooks.onInventory = () => { access = false }
    expect((await call(['draft', document])).body.error.code).toBe('missions_access_off')
    access = true
    hooks.onInventory = () => panes.release('one')
    expect((await call(['draft', document])).body.error.code).toBe('unauthorized')
    expect(store.list()).toHaveLength(0)
  })

  it('does not leak internal errors', async () => {
    hooks.onInventory = () => { throw Object.assign(new Error('ENOENT C:\\private'), { code: 'ENOENT' }) }
    const { reply } = await call(['draft', document])
    expect(reply.ok).toBe(false)
    expect(reply.out).not.toContain('private')
  })

  it('rate limits drafts per pane', async () => {
    for (let i = 0; i < 5; i++) expect((await call(['draft', document])).body.ok).toBe(true)
    expect((await call(['draft', document])).body.error.code).toBe('rate_limited')
    expect((await call(['list'])).body.ok).toBe(true)
  })

  it('is reached through the CLI runner without opening the window', async () => {
    const runner = new CliRunner(() => null)
    const request = { args: ['missions', 'list'], cwd: repo, pane: { id: 'one', token } }
    expect((await runner.execute(request)).ok).toBe(false)
    runner.useMissions(r => bridge.handle(r))
    expect((await runner.execute(request)).ok).toBe(true)
  })
})

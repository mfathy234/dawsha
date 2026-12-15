import { mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { SettingsStore } from '../../src/main/settingsStore'

const project = { id: 'api', name: 'API', folder: 'C:/work/api', defaultAgent: 'claude' as const }
const workspace = { focusedIndex: 0, panes: [{ projectId: 'api', activeIndex: 0, fontSize: 14, tabs: [{ agent: 'claude' as const, label: 'Task', sessionId: 'conversation' }] }] }
const create = () => {
  const directory = mkdtempSync(join(tmpdir(), 'dawsha-layout-snapshots-'))
  return { directory, store: new SettingsStore(join(directory, 'settings.json')) }
}
afterEach(() => vi.useRealTimers())

describe('automatic layout snapshots', () => {
  it('saves open panes and session ids separately from settings, at most every fifteen minutes', () => {
    vi.useFakeTimers(); vi.setSystemTime(1_000_000)
    const { directory, store } = create()
    store.update({ projects: [project], workspace })
    expect(readdirSync(directory)).toContain('layout-snapshots.json')
    store.update({ workspace })
    vi.advanceTimersByTime(15 * 60_000 - 1)
    store.update({ workspace })
    const snapshots = JSON.parse(readFileSync(join(directory, 'layout-snapshots.json'), 'utf8'))
    expect(snapshots).toHaveLength(1)
    expect(snapshots[0]).toEqual({ at: 1_000_000, workspace })
    vi.advanceTimersByTime(1)
    store.update({ workspace })
    expect(store.layoutSnapshots()).toHaveLength(2)
  })

  it('retains the newest 48 snapshots across restarts', () => {
    vi.useFakeTimers(); vi.setSystemTime(1_000_000)
    const { directory, store } = create()
    store.update({ projects: [project], workspace })
    for (let index = 0; index < 50; index += 1) {
      vi.advanceTimersByTime(15 * 60_000)
      store.update({ workspace })
    }
    const restarted = new SettingsStore(join(directory, 'settings.json'))
    restarted.load()
    expect(restarted.layoutSnapshots()).toHaveLength(48)
    expect(restarted.layoutSnapshots()[0].at).toBe(Date.now())
  })

  it('preserves a corrupt snapshot file and starts a fresh history', () => {
    const { directory, store } = create()
    writeFileSync(join(directory, 'layout-snapshots.json'), '{broken')
    store.update({ projects: [project], workspace })
    const backup = readdirSync(directory).find(name => name.startsWith('layout-snapshots.json.corrupt-'))
    expect(backup).toBeTruthy()
    expect(readFileSync(join(directory, backup!), 'utf8')).toBe('{broken')
    expect(store.layoutSnapshots()).toHaveLength(1)
  })

  it('does not write snapshots while disabled or for an empty layout', () => {
    const { directory, store } = create()
    store.update({ projects: [project], agentStatus: { ...store.get().agentStatus, layoutSnapshots: false }, workspace })
    expect(readdirSync(directory)).not.toContain('layout-snapshots.json')
    store.update({ agentStatus: { ...store.get().agentStatus, layoutSnapshots: true }, workspace: { panes: [], focusedIndex: 0 } })
    expect(readdirSync(directory)).not.toContain('layout-snapshots.json')
  })
})

describe('snapshot description', () => {
  it('names the panes by session name, then label', async () => {
    const { describeSnapshot } = await import('../../src/shared/layoutSnapshots')
    const tab = (label: string, name?: string) => ({ agent: 'claude' as const, label, name })
    const workspace = { focusedIndex: 0, panes: [
      { projectId: 'a', tabs: [tab('Claude', 'Platforms')], activeIndex: 0, fontSize: 13 },
      { projectId: 'b', tabs: [tab('Codex')], activeIndex: 0, fontSize: 13 }
    ] }
    expect(describeSnapshot({ at: 0, workspace })).toBe('2 panes: Platforms, Codex')
    expect(describeSnapshot({ at: 0, workspace: { focusedIndex: 0, panes: [workspace.panes[0]] } })).toBe('1 pane: Platforms')
  })
})

describe('layout snapshot timing', () => {
  it('does not read the snapshot file when a snapshot is not due', () => {
    vi.useFakeTimers(); vi.setSystemTime(1_000_000)
    const { directory, store } = create()
    store.update({ projects: [project], workspace })
    writeFileSync(join(directory, 'layout-snapshots.json'), '{broken')
    vi.advanceTimersByTime(60_000)
    store.update({ workspace })
    expect(readdirSync(directory).some(name => name.includes('.corrupt-'))).toBe(false)
  })
})

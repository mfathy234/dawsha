import { describe, expect, it } from 'vitest'
import { miniGroups, miniPipMood, pipSummary, trayPipState } from '../../src/shared/miniPip'
import { miniSession, type MiniSession, type MiniSessionInput } from '../../src/shared/miniWindow'
import { isTrayPipMessage, TRAY_PIP_SIZE, trayPipBitmap } from '../../src/shared/trayPip'
import { SLEEP_AFTER_MS } from '../../src/shared/companion'

const make = (paneId: string, patch: Partial<MiniSessionInput> = {}): MiniSession => miniSession({
  paneId, agent: 'claude', title: paneId, project: '', status: 'idle', attention: 'none',
  tail: '', recap: '', tool: '', idleFor: '', changed: null, todos: [], ...patch
})
const needs = (id: string, project = ''): MiniSession => make(id, { attention: 'needs', project })
const working = (id: string, project = ''): MiniSession => make(id, { status: 'busy', project })

describe('Mini groups', () => {
  it('splits into needs you, working and idle, keeping the order', () => {
    const groups = miniGroups([make('i1'), working('w1'), needs('n1'), make('d1', { attention: 'done' }), working('w2')])
    expect(groups.needs.map(s => s.paneId)).toEqual(['n1'])
    expect(groups.working.map(s => s.paneId)).toEqual(['w1', 'w2'])
    expect(groups.idle.map(s => s.paneId)).toEqual(['i1', 'd1'])
  })
})

describe('Pip summary', () => {
  it('says who needs you and counts the rest, opening that session', () => {
    const summary = pipSummary([needs('n', 'Platforms'), working('a'), working('b'), make('i1'), make('i2'), make('i3'), make('i4')])
    expect(summary).toEqual({ headline: 'Platforms needs you.', detail: '2 working · 4 idle', paneId: 'n' })
  })
  it('counts several waiting sessions and opens the first', () => {
    expect(pipSummary([needs('a'), needs('b')])).toMatchObject({ headline: '2 sessions need you.', paneId: 'a' })
  })
  it('names a single working session, then the quiet and empty cases', () => {
    expect(pipSummary([working('w', 'Dawsha'), make('i')])).toEqual({ headline: 'Dawsha is working.', detail: '1 idle', paneId: 'w' })
    expect(pipSummary([working('a'), working('b')]).headline).toBe('2 sessions working.')
    expect(pipSummary([make('i')])).toEqual({ headline: 'All quiet.', detail: '1 idle', paneId: null })
    expect(pipSummary([])).toEqual({ headline: 'No sessions open.', detail: '', paneId: null })
  })
  it('announces a fresh finish when nothing needs you', () => {
    const done = make('d', { attention: 'done', changed: 2, project: 'Relay', moment: { took: '4 min' } })
    expect(done.fresh).toBe(true)
    expect(pipSummary([done])).toMatchObject({ headline: 'Relay finished.', paneId: 'd' })
  })
})

describe('Pip mood in the Mini window', () => {
  const now = 10_000_000
  it('follows the main companion: waiting beats working, quiet sleeps after a while', () => {
    expect(miniPipMood([needs('a'), working('b')], now, now, true)).toBe('waiting')
    expect(miniPipMood([working('b')], now, now, true)).toBe('working')
    expect(miniPipMood([make('i')], now, now, true)).toBe('idle')
    expect(miniPipMood([make('i')], now - SLEEP_AFTER_MS, now, true)).toBe('sleeping')
  })
  it('shows a fresh finish as done, but never over a waiting session, and sits still when reactions are off', () => {
    const done = make('d', { attention: 'done', changed: 1, moment: { took: '1 min' } })
    expect(miniPipMood([done], now, now, true)).toBe('done')
    expect(miniPipMood([done, needs('n')], now, now, true)).toBe('waiting')
    expect(miniPipMood([needs('n')], now, now, false)).toBe('idle')
  })
})

describe('Pip in the tray icon', () => {
  it('maps counts to a state, needs you first', () => {
    expect(trayPipState(1, 3)).toBe('needs')
    expect(trayPipState(0, 2)).toBe('working')
    expect(trayPipState(0, 0)).toBe('quiet')
  })
  it('draws a 32x32 BGRA face that differs for each state and palette', () => {
    const quiet = trayPipBitmap('quiet', 'mint')
    expect(quiet.length).toBe(TRAY_PIP_SIZE * TRAY_PIP_SIZE * 4)
    expect(quiet[(16 * TRAY_PIP_SIZE + 16) * 4 + 3]).toBe(255)
    expect(quiet[3]).toBe(0)
    expect(trayPipBitmap('needs', 'mint').equals(quiet)).toBe(false)
    expect(trayPipBitmap('working', 'mint').equals(trayPipBitmap('needs', 'mint'))).toBe(false)
    expect(trayPipBitmap('quiet', 'sky').equals(quiet)).toBe(false)
  })
  it('marks needs you with an amber badge in the top right corner', () => {
    const bitmap = trayPipBitmap('needs', 'mint')
    const at = (7 * TRAY_PIP_SIZE + 25) * 4
    expect([bitmap[at], bitmap[at + 1], bitmap[at + 2], bitmap[at + 3]]).toEqual([0x24, 0xa5, 0xf5, 255])
  })
  it('accepts only a known state and palette from the renderer', () => {
    expect(isTrayPipMessage({ state: 'needs', palette: 'mint' })).toBe(true)
    expect(isTrayPipMessage({ state: 'loud', palette: 'mint' })).toBe(false)
    expect(isTrayPipMessage({ state: 'needs', palette: 'pink' })).toBe(false)
    expect(isTrayPipMessage({ state: 'needs', palette: 'mint', extra: 1 })).toBe(false)
    expect(isTrayPipMessage(null)).toBe(false)
  })
})

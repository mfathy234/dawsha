import { beforeEach, describe, expect, it, vi } from 'vitest'

const fixture = vi.hoisted(() => ({ tail: '', title: '', since: 1_000 }))

vi.mock('../../src/renderer/terminals', () => ({ getTerminal: () => ({ tailText: () => fixture.tail }) }))
vi.mock('../../src/renderer/ptyActivity', () => ({ titleOf: () => fixture.title }))
vi.mock('../../src/renderer/stateClock', () => ({ stateSince: () => fixture.since }))
vi.mock('../../src/renderer/agentDetection', () => ({ detectionOptions: () => ({ enhanced: true, titleSpinner: true }) }))

import { stateNoteFor } from '../../src/renderer/stateReason'

const view = { pane: { id: 'p1' }, primaryTabId: 't1', agent: 'codex', now: 9_000 } as never

beforeEach(() => { fixture.tail = ''; fixture.title = ''; fixture.since = 1_000 })

describe('stateNoteFor', () => {
  it('explains a Working pane from its title spinner', () => {
    fixture.title = '⠙ Billing API'
    const note = stateNoteFor(view, 'working')
    expect(note.signals).toEqual(['Title spinner'])
    expect(note.when).toBe('Checked just now')
  })

  it('explains a waiting pane from the screen rule and the time since it started waiting', () => {
    fixture.tail = ['Do you want to proceed?', '❯ 1. Yes', '  2. No, and tell Codex what to do differently (esc)'].join('\n')
    const note = stateNoteFor(view, 'needs')
    expect(note.signals).toEqual(['Screen rule'])
    expect(note.when).toBe('Detected 8 s ago')
  })

  it('falls back to process activity when nothing matched', () => {
    fixture.tail = 'all quiet'
    expect(stateNoteFor(view, 'idle').signals).toEqual(['Process activity'])
  })
})

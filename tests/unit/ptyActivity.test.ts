import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Terminal } from '@xterm/headless'
import { activityDetection, forgetOutput, noteScreen, noteTitle } from '../../src/renderer/ptyActivity'
import { store } from '../../src/renderer/state'
import { defaultSettings } from '../../src/shared/settingsSchema'
import { sessionActivityStatus, sessionState } from '../../src/shared/sessionState'

beforeEach(() => vi.stubGlobal('requestAnimationFrame', (callback: () => void) => { callback(); return 1 }))
afterEach(() => { forgetOutput('term'); store.patch({ settings: defaultSettings() }); vi.unstubAllGlobals() })

describe('title activity', () => {
  it('feeds real OSC title changes into working state until the spinner drops', async () => {
    const term = new Terminal({ allowProposedApi: true })
    term.onTitleChange(title => noteTitle('term', title))
    await new Promise<void>(resolve => term.write('\x1b]0;◐ Thinking\x07', resolve))
    expect(activityDetection('term', 'claude')?.state).toBe('working')
    expect(sessionActivityStatus('idle', activityDetection('term', 'claude')?.state)).toBe('busy')
    await new Promise<void>(resolve => term.write('\x1b]0;Dawsha\x07', resolve))
    expect(sessionActivityStatus('idle', activityDetection('term', 'claude')?.state)).toBe('idle')
    expect(sessionActivityStatus('busy', activityDetection('term', 'claude')?.state)).toBe('busy')
    term.dispose()
  })
  it('releases the spinner when its setting turns off and forgets disposed terminals', () => {
    noteTitle('term', '⠋ Testing')
    const settings = defaultSettings()
    store.patch({ settings: { ...settings, agentStatus: { ...settings.agentStatus, titleSpinner: false } } })
    expect(activityDetection('term', 'claude')).toBeNull()
    store.patch({ settings })
    forgetOutput('term')
    expect(activityDetection('term', 'claude')).toBeNull()
  })
  it('feeds live screen state and keeps approval attention above working', () => {
    noteScreen('term', '› fix the tests\nAllow command?\npress enter to confirm or esc to cancel')
    expect(activityDetection('term', 'codex')?.state).toBe('blocked')
    expect(sessionState({ status: 'busy', attention: 'needs' })).toBe('needs')
    expect(sessionActivityStatus('exited', 'working')).toBe('exited')
  })
})

import { beforeEach, describe, expect, it, vi } from 'vitest'
import { setAgentStatus } from '../../src/renderer/components/agentStatusSettings'
import { store } from '../../src/renderer/state'
import { defaultSettings } from '../../src/shared/settingsSchema'
import { saveSettings } from '../../src/renderer/actions'

vi.mock('../../src/renderer/actions', () => ({ saveSettings: vi.fn(async () => undefined) }))

beforeEach(() => {
  vi.stubGlobal('requestAnimationFrame', (callback: () => void) => { callback(); return 1 })
  store.patch({ settings: defaultSettings() })
  vi.clearAllMocks()
})

describe('Agent status controls', () => {
  it('updates live renderer state and persists the full preference group', () => {
    setAgentStatus('titleSpinner', false)
    expect(store.state.settings.agentStatus.titleSpinner).toBe(false)
    expect(store.state.settings.agentStatus.enhancedDetection).toBe(true)
    expect(saveSettings).toHaveBeenCalledWith({ agentStatus: store.state.settings.agentStatus })
    setAgentStatus('enhancedDetection', false)
    expect(store.state.settings.agentStatus.titleSpinner).toBe(false)
    expect(store.state.settings.agentStatus.enhancedDetection).toBe(false)
  })
})

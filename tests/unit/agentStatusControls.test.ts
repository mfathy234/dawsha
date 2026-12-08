import { beforeEach, describe, expect, it, vi } from 'vitest'
import { requestAgentStatus, setAgentStatus } from '../../src/renderer/agentStatusActions'
import { store } from '../../src/renderer/state'
import { defaultSettings } from '../../src/shared/settingsSchema'
import { saveSettings } from '../../src/renderer/actions'

const confirm = vi.hoisted(() => vi.fn(async () => true))
vi.mock('../../src/renderer/actions', () => ({ saveSettings: vi.fn(async () => undefined) }))
vi.mock('../../src/renderer/components/agentControlDialog', () => ({ confirmAgentControl: confirm }))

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

  it('asks before turning agent control on, and does nothing when declined', async () => {
    confirm.mockResolvedValueOnce(false)
    await requestAgentStatus('agentControl', true)
    expect(store.state.settings.agentStatus.agentControl).toBe(false)
    expect(saveSettings).not.toHaveBeenCalled()
    await requestAgentStatus('agentControl', true)
    expect(confirm).toHaveBeenCalledTimes(2)
    expect(store.state.settings.agentStatus.agentControl).toBe(true)
  })

  it('turns agent control off and flips other switches without asking', async () => {
    setAgentStatus('agentControl', true)
    confirm.mockClear()
    await requestAgentStatus('agentControl', false)
    await requestAgentStatus('peekAgents', false)
    expect(confirm).not.toHaveBeenCalled()
    expect(store.state.settings.agentStatus).toMatchObject({ agentControl: false, peekAgents: false })
  })
})

import { afterEach, describe, expect, it, vi } from 'vitest'
import { createRemotePromptGuard } from '../../src/main/promptGuard'

afterEach(() => vi.useRealTimers())

function setup() {
  let tail = ''
  let enabled = true
  let title = ''
  let agent: 'claude' | 'shell' = 'claude'
  const notice = vi.fn()
  const guard = createRemotePromptGuard({
    snapshot: () => [{ id: 't', agent, projectId: 'p', startedAt: 0, cols: 80, rows: 24, title }],
    tail: async () => tail,
    label: () => 'Maya',
    config: () => ({ guardApproval: enabled, promptStartNotice: enabled, enhancedDetection: true, titleSpinner: true }),
    notice
  })
  return { guard, notice, screen: (text: string) => { tail = text }, title: (text: string) => { title = text }, shell: () => { agent = 'shell' }, disable: () => { enabled = false } }
}

describe('remote programmatic prompts', () => {
  it('does not watch shell commands as agent prompts', async () => {
    vi.useFakeTimers()
    const { guard, shell, notice } = setup()
    shell()
    guard.submitted('t')
    await vi.advanceTimersByTimeAsync(5000)
    expect(notice).not.toHaveBeenCalled()
  })
  it('blocks current approval screens and respects the setting', async () => {
    const { guard, screen, disable } = setup()
    screen('Do you want to proceed?\n1. Yes\n3. No')
    expect(await guard.refusal('t')).toBe('Maya is waiting for your approval; answer it first')
    disable()
    expect(await guard.refusal('t')).toBeNull()
  })

  it('warns only after submission and cancels when a permission prompt appears', async () => {
    vi.useFakeTimers()
    const { guard, screen, notice } = setup()
    await vi.advanceTimersByTimeAsync(5000)
    expect(notice).not.toHaveBeenCalled()
    guard.submitted('t')
    await vi.advanceTimersByTimeAsync(1000)
    screen('Do you want to proceed?\n1. Yes\n3. No')
    await vi.advanceTimersByTimeAsync(4000)
    expect(notice).not.toHaveBeenCalled()
  })

  it('reports a silent remote send after five seconds', async () => {
    vi.useFakeTimers()
    const { guard, notice } = setup()
    guard.submitted('t')
    await vi.advanceTimersByTimeAsync(5000)
    expect(notice).toHaveBeenCalledExactlyOnceWith('Maya did not start; check the pane')
  })

  it('accepts a short title spinner transition even with no terminal text', async () => {
    vi.useFakeTimers()
    const { guard, title, notice } = setup()
    guard.submitted('t')
    await vi.advanceTimersByTimeAsync(500)
    title('⠋ Working')
    await vi.advanceTimersByTimeAsync(150)
    title('Claude Code')
    await vi.advanceTimersByTimeAsync(4350)
    expect(notice).not.toHaveBeenCalled()
  })
})

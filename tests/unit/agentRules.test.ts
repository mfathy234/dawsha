import { afterEach, describe, expect, it } from 'vitest'
import { explainDetection, validateRuleOverrides } from '../../src/shared/agentRules/engine'
import { configurePermissionDetection, detectPermissionPrompt, parsePermissionDetail } from '../../src/shared/permissionPrompt'

afterEach(() => configurePermissionDetection({ enhanced: false }))

describe('declarative agent detection', () => {
  it('uses configured rules for generic approval callers without an agent', () => {
    configurePermissionDetection({ enhanced: true })
    expect(detectPermissionPrompt('│ Allow execution')).toBe(true)
    expect(detectPermissionPrompt('Folder access\nTrust this folder?\nCodex can read, edit, and run files here\nTrust and continue')).toBe(true)
    configurePermissionDetection({ enhanced: false })
    expect(detectPermissionPrompt('│ Allow execution')).toBe(false)
  })
  it.each(['⠋ Working', '⣷ Testing', '◐ Thinking', '◑ Thinking', '◒ Thinking', '◓ Thinking'])('detects a busy title %s', title => {
    for (const agent of ['claude', 'codex'] as const) {
      expect(explainDetection(agent, { text: '', title })?.state).toBe('working')
      expect(explainDetection(agent, { text: '', title }, { titleSpinner: false })).toBeNull()
    }
  })

  it.each([
    ['claude', 'MCP server "github" requests your input\nWhich repository?\n❯ Accept\n  Decline\nEsc to cancel', 'mcp_elicitation'],
    ['claude', 'Run a dynamic workflow?\n❯ Run\n  Cancel\nEsc to cancel', 'dynamic_workflow'],
    ['claude', '──────────\nChoose the project\nEnter to select · ↑↓ to navigate · Esc to cancel', 'blocked_form'],
    ['claude', '──────────\nReview your answers\nEnter to confirm · Esc to cancel', 'blocked_form'],
    ['claude', 'Bash command\nnpm test\nDo you want to proceed?\n❯ Yes\n  No\nEsc to cancel', 'proceed'],
    ['codex', '> You are in C:\\work\\dawsha\nDo you trust the contents of this directory?', 'trust_directory'],
    ['codex', 'Folder access\nTrust this folder?\nCodex can read, edit, and run files here\nTrust and continue', 'trust_directory'],
    ['codex', 'Update available!\n1. Update now\n2. Skip until next version\nPress enter to continue', 'startup_update'],
    ['codex', 'Update available · 0.159\n1. Update now\nenter continue · esc skip', 'startup_update'],
    ['codex', '› fix the tests\nAllow command?\npress enter to confirm or esc to cancel', 'live_blocker'],
    ['gemini', '╭──────────────────╮\n│ Apply this change\n│ ❯ Yes\n│   No\n╰──────────────────╯', 'apply_or_allow'],
    ['gemini', '│ Allow execution\n│ npm test\n│ ❯ Allow once', 'apply_or_allow']
  ] as const)('explains %s %s', (agent, screen, id) => {
    const detection = explainDetection(agent, screen)
    expect(detection?.state).toBe('blocked')
    expect(detection?.ruleId).toBe(`${agent}.${id}`)
    expect(detection?.why).toContain('matched')
    expect(detectPermissionPrompt(screen, agent, true)).toBe(true)
  })

  it('ignores stale Codex blockers above its last prompt', () => {
    const screen = '› earlier task\nWould you like to run this? Yes (y)\nAllow command?\n› new task\nAll done.\n› '
    expect(explainDetection('codex', screen)?.state).not.toBe('blocked')
  })

  it('does not keep Codex working from an elapsed timer above a completed response', () => {
    expect(explainDetection('codex', 'Working (2s • esc to interrupt)\n• Finished the task.\n› ')?.state).not.toBe('working')
    expect(explainDetection('codex', 'Working (2s • esc to interrupt)\n› ')?.state).toBe('working')
    expect(explainDetection('codex', 'Reconnect failed — check the endpoint, then relaunch (2s)\n› ')?.state).not.toBe('working')
  })

  it('does not revive numbered Codex approvals above a newer prompt', () => {
    expect(detectPermissionPrompt('› old task\nDo you want to proceed?\n1. Yes\n2. No\n› next task', 'codex', true)).toBe(false)
  })

  it('keeps title spinner detection independent of enhanced prompt detection', () => {
    expect(explainDetection('claude', { text: '', title: '◒ Thinking' }, { enhanced: false })?.state).toBe('working')
  })

  it('anchors Claude live activity at column zero', () => {
    expect(explainDetection('claude', '* Waiting for 2 background agents to finish')?.state).toBe('working')
    expect(explainDetection('claude', '  * Waiting for 2 background agents to finish')?.state).not.toBe('working')
    expect(explainDetection('claude', '* Processing · 2 MCP tasks still running')?.state).toBe('working')
    expect(explainDetection('claude', '  * Processing · 2 MCP tasks still running')?.state).not.toBe('working')
  })

  it('keeps legacy detection and parsing with enhanced rules disabled', () => {
    const legacy = 'Bash command\nnpm test\nDo you want to proceed?\n❯ 1. Yes\n  2. No'
    expect(detectPermissionPrompt(legacy, 'claude', false)).toBe(true)
    expect(parsePermissionDetail(legacy)).toMatchObject({ tool: 'Bash', target: 'npm test', options: [{ number: 1, kind: 'once' }, { number: 2, kind: 'deny' }] })
    expect(detectPermissionPrompt('│ Allow execution', 'gemini', false)).toBe(false)
  })

  it('resolves user rules by id ahead of built-ins and respects priorities', () => {
    const overrides = validateRuleOverrides({ rules: [{ agent: 'gemini', id: 'apply_or_allow', state: 'idle', priority: 999, region: 'recent', matchers: [{ contains: 'Apply this change' }] }] })
    expect(explainDetection('gemini', '│ Apply this change', { overrides })?.state).toBe('idle')
    expect(explainDetection('gemini', '│ Allow execution', { overrides })).toBeNull()
  })

  it.each([
    [{ rules: 'bad' }, 'rules'],
    [{ rules: [{ agent: 'shell' }] }, 'agent'],
    [{ rules: [{ agent: 'claude', id: 'x', state: 'blocked', priority: 1, region: 'recent', matchers: [{ regex: '[' }] }] }, 'regex'],
    [{ rules: [{ agent: 'claude', id: 'x', state: 'blocked', priority: 1, region: 'recent', matchers: [{}] }] }, 'matcher']
  ])('rejects invalid overrides with a clear reason', (raw, reason) => {
    expect(() => validateRuleOverrides(raw)).toThrow(new RegExp(reason, 'i'))
  })
})

describe('a blocked screen beats the busy title', () => {
  it.each([
    ['claude', 'Bash command\nnpm test\nDo you want to proceed?\n❯ Yes\n  No\nEsc to cancel', 'proceed'],
    ['claude', 'Edit file\nWaiting for permission', 'permission_footer'],
    ['codex', '› fix the tests\nAllow command?\npress enter to confirm or esc to cancel', 'live_blocker'],
    ['codex', '› fix the tests\nApply the patch? [y/n]', 'weak_blocker']
  ] as const)('%s shows %s as blocked while the title spins', (agent, screen, id) => {
    const detection = explainDetection(agent, { text: screen, title: '⠋ Working' })
    expect(detection?.state).toBe('blocked')
    expect(detection?.ruleId).toBe(`${agent}.${id}`)
  })

  it('still reports working from the title when nothing is blocked', () => {
    for (const agent of ['claude', 'codex'] as const) {
      expect(explainDetection(agent, { text: '', title: '⠋ Working' })?.ruleId).toBe(`${agent}.title_working`)
      expect(explainDetection(agent, { text: '❯ ', title: '⠋ Working' })?.state).toBe('working')
    }
  })
  it('stays fast on a prompt with space-padded rows', () => {
    const padded = Array.from({ length: 24 }, () => ' '.repeat(900)).join('\n')
    const screens = [
      `${padded}\n│ Do you want to proceed?\n❯ 1. Yes`,
      `─────\n${padded}\nMCP server "x" requests your input\n${padded}\n  Accept\nesc to cancel`,
      ' '.repeat(24_000)
    ]
    for (const text of screens) {
      const started = performance.now()
      explainDetection('claude', text, { enhanced: true })
      expect(performance.now() - started).toBeLessThan(200)
    }
    expect(explainDetection('claude', screens[0], { enhanced: true })?.ruleId).toBe('claude.proceed')
    expect(explainDetection('claude', screens[1], { enhanced: true })?.ruleId).toBe('claude.mcp_elicitation')
  })
})

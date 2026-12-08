import { describe, expect, it } from 'vitest'
import { explainDetection } from '../../src/shared/agentRules/engine'
import { describeState, formatAge } from '../../src/shared/agentRules/explainFormat'

const mcp = ['New MCP server found in .mcp.json: ledger-db', 'It can run code on this computer.', '', '❯ 1. Accept', '  2. Decline', 'Esc to cancel · Enter to confirm'].join('\n')

describe('formatAge', () => {
  it('speaks in seconds, minutes and hours', () => {
    expect(formatAge(0)).toBe('just now')
    expect(formatAge(8_000)).toBe('8 s ago')
    expect(formatAge(94_000)).toBe('1 min ago')
    expect(formatAge(3 * 3_600_000)).toBe('3 h ago')
  })
})

describe('describeState', () => {
  it('names the screen rule, the evidence and the time for a blocked state', () => {
    const detection = explainDetection('claude', mcp)
    const note = describeState({ state: 'needs', agent: 'claude', detection, screen: mcp, since: 1_000, now: 9_000 })
    expect(note.title).toBe('Why Needs you?')
    expect(note.signals).toEqual(['Screen rule'])
    expect(note.rule.startsWith('Claude')).toBe(true)
    expect(note.when).toBe('Detected 8 s ago')
    expect(note.snippet?.lines.length).toBeGreaterThan(0)
    expect(note.snippet?.lines[note.snippet.highlight]).toMatch(/Accept|Decline|Esc|Do you want/i)
  })

  it('reports the title spinner as the signal for Working', () => {
    const screen = { title: '⠙ Billing API', text: '' }
    const detection = explainDetection('codex', screen)
    const note = describeState({ state: 'working', agent: 'codex', detection, screen: screen.text, title: screen.title, since: 5_000, now: 5_400 })
    expect(note.title).toBe('Why Working?')
    expect(note.signals).toEqual(['Title spinner'])
    expect(note.matched).toContain('⠙')
    expect(note.snippet).toBeNull()
  })

  it('falls back to process activity when no rule matched', () => {
    const note = describeState({ state: 'idle', agent: 'gemini', detection: null, screen: 'ready', since: 0, now: 94_000 })
    expect(note.title).toBe('Why Idle?')
    expect(note.signals).toEqual(['Process activity'])
    expect(note.rule).toBe('Gemini · no rule matched')
    expect(note.when).toBe('Since 1 min ago')
  })

  it('carries the rule id so the override file can name it', () => {
    const detection = explainDetection('claude', mcp)
    expect(describeState({ state: 'needs', agent: 'claude', detection, screen: mcp, since: 0, now: 1 }).ruleId).toBe(detection?.ruleId)
  })
})

import { describe, expect, it } from 'vitest'
import { explainDetection } from '../../src/shared/agentRules/engine'
import { claudeRules } from '../../src/shared/agentRules/claude'
import { codexRules } from '../../src/shared/agentRules/codex'
import { geminiRules } from '../../src/shared/agentRules/gemini'
import type { AgentRule, Matcher } from '../../src/shared/agentRules/types'

const BUDGET_MS = 50
const REGION = 24_000
const statusLines = ['• Working (12s)', 'Thinking… (12s • esc to interrupt)', '* Running… (12s · 1 MCP task still running)']
const fill = (unit: string): string => unit.repeat(Math.ceil(REGION / unit.length)).slice(0, REGION)
const indented = (status: string, indent: number, last: string): string =>
  [status, ...Array.from({ length: 10 }, (_, i) => `${' '.repeat(indent)}output line ${i}`), last].join('\n')

const inputs: Record<string, string> = {
  spacePadding: fill(' '),
  spacePaddingThenText: `${fill(' ')}x`,
  boxDrawing: fill('─'),
  boxRows: fill(`│${' '.repeat(100)}│\n`),
  oneHugeLine: fill('lorem ipsum (1s dolor '),
  mixedIndents: ['• Working (12s)', ...Array.from({ length: 30 }, (_, i) => ' '.repeat((i * 7) % 40) + (i % 3 ? 'row ' + i : '')), 'Summary'].join('\n'),
  ...Object.fromEntries(statusLines.flatMap((status, s) => [4, 8, 40].map(indent => [`status${s}Indent${indent}`, indented(status, indent, 'Summary')]))),
  indentedBlankTail: indented('• Working (12s)', 8, '        '),
  repeatedStatus: fill('Working (1s)\n \n'),
  // A real Claude screen from a wide pane: the spinner line, then rows of padding spaces (claude.background_mcp took 550 ms on it).
  spinnerThenPaddedRows: [
    `✻ Waiting for 3 background agents to finish${' '.repeat(160)}`,
    `${' '.repeat(200)}● Agent "Chat diagrams" is waiting on its own background work · 8m 37s${' '.repeat(140)}`,
    `${' '.repeat(200)}● The other two workers are still going.${' '.repeat(170)}`,
    `${' '.repeat(190)}✻ Waiting for 2 background agents to finish`,
    '',
    `${'─'.repeat(1000)} ⏵⏵ bypass permissions on · 4 background tasks · ↓ to manage`,
    '  ● main',
    '  ◯ worker  waiting on 2 shells · Chat diagrams · since 9:13 PM'
  ].join('\n')
}

const leaves = (matcher: Matcher): Matcher[] => {
  const children = [...(matcher.all ?? []), ...(matcher.any ?? []), ...(matcher.not ? [matcher.not] : [])]
  return children.length ? children.flatMap(leaves) : [matcher]
}
const regexLeaves = (rules: readonly AgentRule[]): number => rules.flatMap(rule => rule.matchers.flatMap(leaves)).filter(leaf => leaf.regex !== undefined).length

describe('agent rule regex cost', () => {
  it('has regex leaves for every built-in agent', () => {
    for (const rules of [claudeRules, codexRules, geminiRules]) expect(regexLeaves(rules)).toBeGreaterThan(0)
  })

  for (const agent of ['claude', 'codex', 'gemini'] as const) {
    for (const [name, text] of Object.entries(inputs)) {
      it(`${agent} detection stays under ${BUDGET_MS} ms on ${name}`, () => {
        const started = performance.now()
        explainDetection(agent, { text, title: '' })
        explainDetection(agent, { text }, { enhanced: true })
        expect(performance.now() - started).toBeLessThan(BUDGET_MS)
      })
    }
  }
})

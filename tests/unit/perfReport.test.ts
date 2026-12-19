import { describe, expect, it } from 'vitest'
import { compareMemory, renderMarkdown, type Baseline } from '../perf/baseline/report'

const MiB = 1024 * 1024
const summary = (p50: number, p95: number) => ({ count: 60, min: p50, max: p95, mean: p50, p50, p95 })

const base: Baseline = {
  version: '1.16.5',
  commit: '6689dc15',
  createdAt: '2026-12-19T10:00:00.000Z',
  sizes: { setup: 152_890_826, portable: 152_667_101 },
  scenarios: [
    { scenario: 'nine-panes', memory: summary(500 * MiB, 520.25 * MiB), latencyMs: summary(8, 14.5) },
    { scenario: 'idle', memory: summary(300 * MiB, 310.5 * MiB) }
  ]
}

describe('renderMarkdown', () => {
  it('renders sizes and scenarios in a fixed format', () => {
    expect(renderMarkdown(base)).toBe([
      '# Baseline 1.16.5 (6689dc15)',
      '',
      'Recorded 2026-12-19T10:00:00.000Z',
      '',
      '| Asset | MiB |',
      '|---|---|',
      '| Setup | 145.8 |',
      '| Portable | 145.6 |',
      '',
      '| Scenario | Memory p50 MiB | Memory p95 MiB | Key-to-echo p95 ms |',
      '|---|---|---|---|',
      '| nine-panes | 500.0 | 520.3 | 14.5 |',
      '| idle | 300.0 | 310.5 | - |',
      ''
    ].join('\n'))
  })
  it('omits the asset table when no sizes were recorded', () => {
    const text = renderMarkdown({ ...base, sizes: {} })
    expect(text).not.toContain('| Asset |')
    expect(text).toContain('| Scenario |')
  })
})

describe('compareMemory', () => {
  it('compares p95 for scenarios in both, sorted by name', () => {
    const next: Baseline = { ...base, version: 'native-0.1', scenarios: [
      { scenario: 'idle', memory: summary(100 * MiB, 103.5 * MiB) },
      { scenario: 'nine-panes', memory: summary(200 * MiB, 260.125 * MiB) },
      { scenario: 'native-only', memory: summary(1, 1) }
    ] }
    expect(compareMemory(base, next)).toEqual([
      { scenario: 'idle', baseP95: 310.5 * MiB, nextP95: 103.5 * MiB, ratio: 0.333 },
      { scenario: 'nine-panes', baseP95: 520.25 * MiB, nextP95: 260.125 * MiB, ratio: 0.5 }
    ])
  })
})

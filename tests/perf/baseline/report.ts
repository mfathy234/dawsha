import type { Summary } from './stats'

/** Represents the result of a specific performance scenario. */
export interface ScenarioResult {
  scenario: string
  memory: Summary
  latencyMs?: Summary
}

/** Represents a baseline performance record. */
export interface Baseline {
  version: string
  commit: string
  createdAt: string
  sizes: { setup?: number; portable?: number; installed?: number }
  scenarios: ScenarioResult[]
}

/** Renders the baseline data as a Markdown table and summary. */
export function renderMarkdown(b: Baseline): string {
  const lines: string[] = [
    `# Baseline ${b.version} (${b.commit})`,
    '',
    `Recorded ${b.createdAt}`,
    ''
  ]

  const sizeKeys = ['setup', 'portable', 'installed'] as const
  const hasSizes = sizeKeys.some(key => b.sizes && b.sizes[key] !== undefined)

  if (hasSizes) {
    lines.push('| Asset | MiB |')
    lines.push('|---|---|')
    for (const key of sizeKeys) {
      const val = b.sizes?.[key]
      if (val !== undefined) {
        const label = key === 'setup' ? 'Setup' : key === 'portable' ? 'Portable' : 'Installed'
        const miB = (val / 1048576).toFixed(1)
        lines.push(`| ${label} | ${miB} |`)
      }
    }
    lines.push('')
  }

  lines.push('| Scenario | Memory p50 MiB | Memory p95 MiB | Key-to-echo p95 ms |')
  lines.push('|---|---|---|---|')
  for (const s of b.scenarios) {
    const p50 = (s.memory.p50 / 1048576).toFixed(1)
    const p95 = (s.memory.p95 / 1048576).toFixed(1)
    const lat = s.latencyMs ? s.latencyMs.p95.toFixed(1) : '-'
    lines.push(`| ${s.scenario} | ${p50} | ${p95} | ${lat} |`)
  }

  lines.push('')
  return lines.join('\n')
}

/** Compares memory usage between two baselines for scenarios present in both. */
export function compareMemory(base: Baseline, next: Baseline): {
  scenario: string
  baseP95: number
  nextP95: number
  ratio: number
}[] {
  const results: { scenario: string; baseP95: number; nextP95: number; ratio: number }[] = []

  for (const sNext of next.scenarios) {
    const sBase = base.scenarios.find(s => s.scenario === sNext.scenario)
    if (sBase) {
      const ratio = Math.round((sNext.memory.p95 / sBase.memory.p95) * 1000) / 1000
      results.push({
        scenario: sNext.scenario,
        baseP95: sBase.memory.p95,
        nextP95: sNext.memory.p95,
        ratio
      })
    }
  }

  return results.sort((a, b) => a.scenario.localeCompare(b.scenario))
}

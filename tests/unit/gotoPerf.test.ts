import { describe, expect, it } from 'vitest'
import { GotoIndex, fileItems } from '../../src/shared/goto/index'

const SYLLABLES = ['or', 'der', 'con', 'trol', 'ler', 'ser', 'vice', 're', 'po', 'si', 'to', 'ry', 'cus', 'tom', 'in', 'voice', 'to', 'tal', 'ca', 'che', 'man', 'a', 'ger', 'han', 'dle', 'fac', 'bui', 'par', 'sto', 'view', 'mod', 'el', 'fig', 'ut', 'dex']
const FOLDERS = ['src', 'lib', 'app', 'web', 'api', 'core', 'shared', 'tests', 'utils', 'components']

function corpus(count: number, words: readonly string[]): string[] {
  let seed = 7
  const next = (limit: number): number => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return (seed >> 8) % limit }
  const word = (): string => words[next(words.length)]
  return Array.from({ length: count }, (_, i) => {
    const name = `${word()}${word()}${word()}`.replace(/^./, (c) => c.toUpperCase()) + (next(2) ? word().replace(/^./, (c) => c.toUpperCase()) : '') + (i % 7 === 0 ? i : '')
    return `${FOLDERS[next(FOLDERS.length)]}/${FOLDERS[next(FOLDERS.length)]}/${word()}/${name}.ts`
  })
}

const median = (values: number[]): number => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)]
const QUERIES = ['o', 'oc', 'OC', 'oCtr', 'ordc', 'OrdCont', 'zz', 'invtot', 'qx9', 'sto', 'ServiceV']

function measure(paths: string[]): { median: number; worst: number } {
  const index = new GotoIndex()
  index.set('file', fileItems(paths))
  for (const query of QUERIES) index.search('file', query, 50)
  const costs: number[] = []
  for (let round = 0; round < 7; round++) {
    for (const query of QUERIES) {
      const start = performance.now()
      index.search('file', query, 50)
      costs.push(performance.now() - start)
    }
  }
  return { median: median(costs), worst: Math.max(...costs) }
}

describe('Go to Everything speed', () => {
  it('searches 50,000 files in under 16 ms per keystroke', () => {
    const result = measure(corpus(50_000, SYLLABLES))
    console.info(`goto perf (50,000 files): median ${result.median.toFixed(2)} ms, worst ${result.worst.toFixed(2)} ms`)
    expect(result.median).toBeLessThan(16)
  })

  it('stays fast when most names share the letters of the query', () => {
    const result = measure(corpus(50_000, ['Orders', 'Controller', 'Service', 'Repository', 'Customer', 'Invoice', 'Total', 'Cache']))
    console.info(`goto perf (50,000 look-alike files): median ${result.median.toFixed(2)} ms, worst ${result.worst.toFixed(2)} ms`)
    expect(result.median).toBeLessThan(16)
  })
})

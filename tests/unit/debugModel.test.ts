import { describe, expect, it } from 'vitest'
import type { RunApp, RunConfig } from '../../src/shared/debug'
import { breakpointKind, chosenConfig, envText, formatElapsed, groupConfigs, inlineValues, liveApps, nextPort, parseEnv, portOfUrl, stripAnsi, tabApps, toggleBreakpoint } from '../../src/renderer/files/debug/model'

const config = (id: string, group: string, kind: RunConfig['kind'] = 'net'): RunConfig => ({ id, name: id, app: id, group, groupShort: group, kind, source: 'a', cwd: '.', canDebug: true, canHot: false, custom: kind === 'custom', command: '', args: '', env: {} })
const app = (id: string, status: RunApp['status'], startedAt: number, folder = '/p'): RunApp => ({ id, configId: id, folder, name: id, kind: 'net', mode: 'run', status, startedAt })

describe('run bar model', () => {
  it('formats elapsed time', () => {
    expect(formatElapsed(0)).toBe('00:00')
    expect(formatElapsed(84_000)).toBe('01:24')
    expect(formatElapsed(3_725_000)).toBe('1:02:05')
    expect(formatElapsed(-5)).toBe('00:00')
  })

  it('groups configurations in first-seen order with saved ones last', () => {
    const groups = groupConfigs([config('a', 'Custom', 'custom'), config('b', '.NET'), config('c', 'Node', 'node'), config('d', '.NET')])
    expect(groups.map((entry) => entry.group)).toEqual(['.NET', 'Node', 'Custom'])
    expect(groups[0].items.map((item) => item.id)).toEqual(['b', 'd'])
  })

  it('picks the selected configuration or the first', () => {
    const list = [config('a', 'g'), config('b', 'g')]
    expect(chosenConfig(list, 'b')?.id).toBe('b')
    expect(chosenConfig(list, 'zzz')?.id).toBe('a')
    expect(chosenConfig([], null)).toBeNull()
  })

  it('lists live apps of a checkout oldest first and keeps failed ones as tabs', () => {
    const apps = [app('b', 'running', 2), app('a', 'building', 1), app('c', 'exited', 3), app('d', 'failed', 4), app('e', 'running', 5, '/other')]
    expect(liveApps(apps, '/p').map((entry) => entry.id)).toEqual(['a', 'b'])
    expect(tabApps(apps, '/p').map((entry) => entry.id)).toEqual(['a', 'b', 'd'])
  })

  it('reads the port of an address and offers the next one', () => {
    expect(portOfUrl('https://localhost:7141')).toBe(7141)
    expect(portOfUrl('http://localhost:5173/app')).toBe(5173)
    expect(portOfUrl('http://example.com')).toBeNull()
    expect(nextPort(5000)).toBe(5001)
  })

  it('strips colour codes from output', () => {
    expect(stripAnsi('\u001b[32minfo\u001b[0m: ready')).toBe('info: ready')
  })

  it('round-trips environment text and skips bad lines', () => {
    expect(parseEnv('A=1\nbad line\nB=x=y\n=z')).toEqual({ A: '1', B: 'x=y' })
    expect(envText({ A: '1', B: '2' })).toBe('A=1\nB=2')
  })
})

describe('breakpoint model', () => {
  it('toggles without mutating and keeps lines sorted', () => {
    const start = [{ line: 10, enabled: true }]
    const added = toggleBreakpoint(start, 4)
    expect(added.map((item) => item.line)).toEqual([4, 10])
    expect(start).toHaveLength(1)
    expect(toggleBreakpoint(added, 4)).toEqual(start)
  })

  it('names the gutter kind', () => {
    expect(breakpointKind({ line: 1, enabled: true })).toBe('breakpoint')
    expect(breakpointKind({ line: 1, enabled: false })).toBe('breakpoint-disabled')
    expect(breakpointKind({ line: 1, enabled: true, condition: 'x > 1' })).toBe('breakpoint-condition')
    expect(breakpointKind({ line: 1, enabled: true, hitCondition: '3' })).toBe('breakpoint-condition')
    expect(breakpointKind({ line: 1, enabled: true, logMessage: 'hi', condition: 'x' })).toBe('logpoint')
  })
})

describe('inline values', () => {
  const lines = [{ line: 1, text: 'var order = Load(id);' }, { line: 2, text: 'var total = order.Total + tax;' }, { line: 3, text: 'return total;' }, { line: 4, text: 'order = null' }]
  const locals = [{ name: 'order', value: '{Order #42}', ref: 5 }, { name: 'total', value: '124.00', ref: 0 }, { name: 'tax', value: '9', ref: 0 }]

  it('shows named locals on the lines up to the stop', () => {
    const result = inlineValues(lines, locals, 3)
    expect(result.map((item) => item.line)).toEqual([1, 2, 3])
    expect(result[1].after).toBe('  total = 124.00, order = {Order #42}, tax = 9')
  })

  it('cuts long values and ignores unknown names', () => {
    const long = inlineValues([{ line: 1, text: 'x' }], [{ name: 'x', value: 'a'.repeat(100), ref: 0 }], 1)
    expect(long[0].after.length).toBeLessThan(60)
    expect(inlineValues([{ line: 1, text: 'nothing here' }], locals, 1)).toEqual([])
    expect(inlineValues(lines, [], 4)).toEqual([])
  })
})

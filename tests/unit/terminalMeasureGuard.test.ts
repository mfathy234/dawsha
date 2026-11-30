import { describe, expect, it, vi } from 'vitest'
import type { Terminal } from '@xterm/xterm'
import { guardHiddenMeasure } from '../../src/renderer/terminalMeasureGuard'

const fakeTerminal = (cache: unknown): Terminal => ({ _core: { _renderService: { _renderer: { value: { _widthCache: cache } } } } }) as unknown as Terminal

describe('hidden terminal measure guard', () => {
  it('answers 0 without measuring while hidden, and measures for real once visible', () => {
    const measure = vi.fn((_text: string, _variant: number) => 9)
    const cache = { _measure: measure }
    let visible = false
    expect(guardHiddenMeasure(fakeTerminal(cache), () => visible)).toBe(true)
    expect(cache._measure('W', 0)).toBe(0)
    expect(measure).not.toHaveBeenCalled()
    visible = true
    expect(cache._measure('W', 0)).toBe(9)
    expect(measure).toHaveBeenCalledWith('W', 0)
  })

  it('wraps a cache only once', () => {
    const measure = vi.fn((_text: string, _variant: number) => 9)
    const cache = { _measure: measure }
    const term = fakeTerminal(cache)
    guardHiddenMeasure(term, () => true)
    guardHiddenMeasure(term, () => true)
    cache._measure('a', 0)
    expect(measure).toHaveBeenCalledOnce()
  })

  it('leaves a renderer without a width cache alone, as the WebGL one is', () => {
    expect(guardHiddenMeasure(fakeTerminal(undefined), () => false)).toBe(false)
    expect(guardHiddenMeasure({} as Terminal, () => false)).toBe(false)
  })
})

import { describe, expect, it } from 'vitest'
import { actionTargets, type SelectionState, clickSelection, extendSelection, rangeBetween } from '../../src/renderer/files/treeSelect'

const order = ['a', 'b', 'c', 'd', 'e']
const none = { selected: new Set<string>(), anchor: null }

describe('tree selection', () => {
  it('a plain click clears the selection and sets the anchor', () => {
    const next = clickSelection({ selected: new Set(['a', 'b']), anchor: 'a' }, order, 'c', { ctrl: false, shift: false })
    expect([...next.selected]).toEqual([])
    expect(next.anchor).toBe('c')
  })

  it('Ctrl or Cmd click toggles one row', () => {
    const one = clickSelection(none, order, 'b', { ctrl: true, shift: false })
    const two = clickSelection(one, order, 'd', { ctrl: true, shift: false })
    expect([...two.selected]).toEqual(['b', 'd'])
    expect([...clickSelection(two, order, 'b', { ctrl: true, shift: false }).selected]).toEqual(['d'])
  })

  it('Shift click selects from the anchor in either direction', () => {
    const anchored = clickSelection(none, order, 'b', { ctrl: false, shift: false })
    expect([...clickSelection(anchored, order, 'd', { ctrl: false, shift: true }).selected]).toEqual(['b', 'c', 'd'])
    expect([...clickSelection(anchored, order, 'a', { ctrl: false, shift: true }).selected]).toEqual(['a', 'b'])
  })

  it('Shift+Arrow grows and shrinks the range from the anchor', () => {
    let state: SelectionState = { selected: new Set<string>(), anchor: 'b' }
    state = extendSelection(state, order, 'c')
    state = extendSelection(state, order, 'd')
    expect([...state.selected]).toEqual(['b', 'c', 'd'])
    state = extendSelection(state, order, 'c')
    expect([...state.selected]).toEqual(['b', 'c'])
  })

  it('rangeBetween copes with a row that is no longer listed', () => {
    expect(rangeBetween(order, 'x', 'c')).toEqual(['c'])
    expect(rangeBetween(order, 'x', 'y')).toEqual([])
  })

  it('actions apply to the selection when the row is in it, otherwise to the row alone', () => {
    const selected = new Set(['src/a.ts', 'src/b.ts'])
    expect(actionTargets(selected, 'src/a.ts')).toEqual(['src/a.ts', 'src/b.ts'])
    expect(actionTargets(selected, 'other.ts')).toEqual(['other.ts'])
  })

  it('folds picks inside a picked folder into the folder', () => {
    expect(actionTargets(new Set(['src', 'src/a.ts', 'srcx.ts']), 'src')).toEqual(['src', 'srcx.ts'])
  })
})

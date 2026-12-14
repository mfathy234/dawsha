import { describe, expect, it } from 'vitest'
import { selectMenuIndex, selectMenuMaxHeight, selectMenuPosition } from '../../src/renderer/components/selectMenu'

const options = [
  { label: 'Alpha' }, { label: 'Blocked', disabled: true },
  { label: 'Budget' }, { label: 'Beta' }, { label: 'Gamma' }
]

describe('dropdown keyboard navigation', () => {
  it('moves with arrows, skips disabled options and stops at the ends', () => {
    expect(selectMenuIndex(options, 0, 'ArrowDown')).toBe(2)
    expect(selectMenuIndex(options, 2, 'ArrowUp')).toBe(0)
    expect(selectMenuIndex(options, 4, 'ArrowDown')).toBe(4)
    expect(selectMenuIndex(options, 0, 'ArrowUp')).toBe(0)
  })

  it('uses Home and End to reach enabled endpoints', () => {
    expect(selectMenuIndex(options, 2, 'Home')).toBe(0)
    expect(selectMenuIndex([...options, { label: 'Hidden', disabled: true }], 0, 'End')).toBe(4)
  })

  it('cycles matching letters case-insensitively and wraps', () => {
    expect(selectMenuIndex(options, 0, 'b')).toBe(2)
    expect(selectMenuIndex(options, 2, 'B')).toBe(3)
    expect(selectMenuIndex(options, 3, 'b')).toBe(2)
    expect(selectMenuIndex(options, 2, 'z')).toBe(2)
  })

  it('handles empty and entirely disabled menus', () => {
    expect(selectMenuIndex([], -1, 'ArrowDown')).toBe(-1)
    expect(selectMenuIndex([{ label: 'Alpha', disabled: true }], -1, 'Home')).toBe(-1)
  })
})

describe('dropdown placement', () => {
  const anchor = { left: 100, top: 600, bottom: 628 }
  it('opens below the trigger and stays inside the window', () => {
    expect(selectMenuPosition(anchor, { width: 200, height: 120 }, { width: 800 }, true)).toEqual({ left: 100, top: 634 })
    expect(selectMenuPosition({ ...anchor, left: 700 }, { width: 200, height: 120 }, { width: 800 }, true).left).toBe(592)
    expect(selectMenuPosition({ ...anchor, left: -20 }, { width: 200, height: 120 }, { width: 800 }, true).left).toBe(8)
  })
  it('flips above the trigger by the menu height and never leaves the top edge', () => {
    expect(selectMenuPosition(anchor, { width: 200, height: 120 }, { width: 800 }, false).top).toBe(474)
    expect(selectMenuPosition(anchor, { width: 200, height: 900 }, { width: 800 }, false).top).toBe(8)
  })
  it('caps the list height and keeps a usable minimum', () => {
    expect(selectMenuMaxHeight(900)).toBe(300)
    expect(selectMenuMaxHeight(150)).toBe(150)
    expect(selectMenuMaxHeight(-5)).toBe(32)
  })
})

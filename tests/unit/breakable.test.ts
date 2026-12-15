import { describe, expect, it } from 'vitest'
import { breakPoints } from '../../src/renderer/files/breakable'

describe('breakPoints', () => {
  it('splits a long type name at its word boundaries', () => {
    expect(breakPoints('OrdersControllerTests')).toEqual(['Orders', 'Controller', 'Tests'])
  })

  it('keeps separators with the word before them', () => {
    expect(breakPoints('Get_sums_line_totals')).toEqual(['Get_', 'sums_', 'line_', 'totals'])
    expect(breakPoints('Shop.Api.Tests')).toEqual(['Shop.', 'Api.', 'Tests'])
  })

  it('never loses a character', () => {
    for (const text of ['Shop.Orders.OrderService.Load(Guid)', 'a-b/c\\dE', '']) expect(breakPoints(text).join('')).toBe(text)
  })
})

export const ROW_HEIGHT = 28
export const OVERSCAN = 8

export interface RowWindow {
  first: number
  last: number
}

/** The rows [first, last) to draw for a scroll position: the ones in view plus a few above and below. */
export function rowWindow(scrollTop: number, viewport: number, total: number, rowHeight = ROW_HEIGHT, overscan = OVERSCAN): RowWindow {
  if (total <= 0) return { first: 0, last: 0 }
  const top = Math.min(Math.max(0, scrollTop), Math.max(0, total * rowHeight - viewport))
  const first = Math.max(0, Math.floor(top / rowHeight) - overscan)
  const last = Math.min(total, Math.ceil((top + Math.max(viewport, rowHeight)) / rowHeight) + overscan)
  return { first: Math.min(first, total), last: Math.max(last, Math.min(first, total)) }
}

/** The scroll position that brings a row fully into view, or the current one when it already is. */
export function scrollToRow(index: number, scrollTop: number, viewport: number, rowHeight = ROW_HEIGHT): number {
  const top = index * rowHeight
  const bottom = top + rowHeight
  if (top < scrollTop) return top
  if (bottom > scrollTop + viewport) return Math.max(0, bottom - viewport)
  return scrollTop
}

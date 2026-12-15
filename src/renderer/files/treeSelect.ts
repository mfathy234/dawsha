export interface SelectionState {
  selected: ReadonlySet<string>
  anchor: string | null
}

export interface ClickMods {
  ctrl: boolean
  shift: boolean
}

/** The paths from one row to another, both included, in the order the rows are shown. */
export function rangeBetween(order: readonly string[], from: string, to: string): string[] {
  const a = order.indexOf(from)
  const b = order.indexOf(to)
  if (a < 0 || b < 0) return b >= 0 ? [to] : []
  return order.slice(Math.min(a, b), Math.max(a, b) + 1)
}

/** What a click does to the selection: Ctrl/Cmd toggles the row, Shift selects from the anchor, a plain click clears it. */
export function clickSelection(state: SelectionState, order: readonly string[], path: string, mods: ClickMods): SelectionState {
  if (mods.shift) {
    const anchor = state.anchor ?? path
    return { selected: new Set(rangeBetween(order, anchor, path)), anchor }
  }
  if (mods.ctrl) {
    const next = new Set(state.selected)
    if (next.has(path)) next.delete(path)
    else next.add(path)
    return { selected: next, anchor: path }
  }
  return { selected: new Set(), anchor: path }
}

/** Shift+Arrow: the selection grows or shrinks from the anchor to the row the cursor moved to. */
export function extendSelection(state: SelectionState, order: readonly string[], cursor: string): SelectionState {
  const anchor = state.anchor ?? cursor
  return { selected: new Set(rangeBetween(order, anchor, cursor)), anchor }
}

/** What an action applies to: the selection when the row is in it, otherwise just the row. Nested picks fold into their folder. */
export function actionTargets(selected: ReadonlySet<string>, path: string): string[] {
  const picked = selected.has(path) ? [...selected] : [path]
  const sorted = picked.sort()
  return sorted.filter((item) => !sorted.some((other) => other !== item && item.startsWith(`${other}/`)))
}

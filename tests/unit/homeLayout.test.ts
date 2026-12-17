import { describe, expect, it } from 'vitest'
import { addWidget, applyPreset, defaultHomeLayout, GRID_COLUMNS, hiddenWidgets, HOME_PRESETS, MAX_ROWS, moveWidget, removeWidget, resizeWidget, rowsFor, sanitizeHomeLayout, spanFor, WIDGET_IDS, WIDGETS } from '../../src/shared/homeLayout'
import { addHomeTodo, clearDoneHomeTodos, moveHomeTodo, removeHomeTodo, sanitizeHomeTodos, toggleHomeTodo } from '../../src/shared/homeTodos'
import { defaultSettings, migrateSettings } from '../../src/shared/settingsSchema'

const ids = (layout: { widgets: { id: string }[] }): string[] => layout.widgets.map(widget => widget.id)

describe('home layout', () => {
  it('starts with the Board, opening on start, comfortable', () => {
    const layout = defaultHomeLayout()
    expect(ids(layout)).toEqual(['welcome', 'needs', 'pr', 'limits', 'day', 'upnext', 'pip', 'tokens'])
    expect(WIDGET_IDS.length).toBeGreaterThan(ids(layout).length)
    expect(layout.openOnStart).toBe(true)
    expect(layout.density).toBe('comfortable')
    expect(hiddenWidgets(layout)).toContain('todo')
  })

  it('moves a profile that never customised Home to the Board and keeps customised ones', () => {
    const overview = HOME_PRESETS.find(preset => preset.id === 'overview')?.widgets() ?? []
    expect(ids(sanitizeHomeLayout({ widgets: overview, density: 'comfortable', openOnStart: true }))).toEqual(ids(defaultHomeLayout()))
    expect(sanitizeHomeLayout({ widgets: overview, openOnStart: false }).openOnStart).toBe(false)
    expect(ids(sanitizeHomeLayout({ widgets: [...overview].reverse() }))).toEqual(ids({ widgets: [...overview].reverse() }))
    expect(ids(sanitizeHomeLayout({ widgets: overview, density: 'compact' }))).toEqual(ids({ widgets: overview }))
    // Saved by 1.16.5 or later, Overview is a choice.
    expect(ids(sanitizeHomeLayout({ widgets: overview, version: 2 }))).toEqual(ids({ widgets: overview }))
  })

  it('reflows the Board into two columns, then one', () => {
    expect([spanFor(9, 6, 'welcome'), spanFor(3, 6, 'needs'), spanFor(3, 6, 'pr'), spanFor(6, 6, 'day'), spanFor(9, 1, 'welcome')]).toEqual([6, 2, 3, 6, 1])
    expect(spanFor(9, 12, 'welcome')).toBe(9)
    expect(spanFor(5, 6, 'pip')).toBe(6)
    expect(rowsFor('welcome', 9, 4, 6)).toBe(5)
    expect(rowsFor('welcome', 9, 4, 12)).toBe(4)
    expect(rowsFor('welcome', 6, 4, 6)).toBe(4)
  })

  it('every preset fills whole rows of the 12-column grid', () => {
    // Placed with CSS dense auto-flow: simulate it on an occupancy grid and check no row is left part-filled.
    for (const preset of HOME_PRESETS) {
      const filled: boolean[][] = []
      const free = (r: number, c: number, w: number, h: number): boolean => { for (let y = r; y < r + h; y++) for (let x = c; x < c + w; x++) if (filled[y]?.[x]) return false; return true }
      for (const { w, h } of preset.widgets()) {
        let placed = false
        for (let r = 0; !placed; r++) for (let c = 0; c + w <= GRID_COLUMNS && !placed; c++) {
          if (!free(r, c, w, h)) continue
          for (let y = r; y < r + h; y++) { filled[y] ??= []; for (let x = c; x < c + w; x++) filled[y][x] = true }
          placed = true
        }
      }
      for (const [row, cells] of filled.entries()) expect(Array.from({ length: GRID_COLUMNS }, (_, x) => Boolean(cells?.[x])), `${preset.id} row ${row}`).not.toContain(false)
    }
  })

  it('drops unknown and repeated widgets, clamps sizes, reads old named widths, keeps an emptied dashboard empty', () => {
    const layout = sanitizeHomeLayout({ widgets: [{ id: 'todo', w: 7, h: 99 }, { id: 'todo', w: 2 }, { id: 'nope' }, { id: 'prs', size: 'l' }, { id: 'focus', w: 0, h: 0 }, 'x'], openOnStart: false, density: 'compact' })
    expect(layout).toEqual({ widgets: [{ id: 'todo', w: 7, h: MAX_ROWS }, { id: 'prs', w: 9, h: WIDGETS.prs.h }, { id: 'focus', w: WIDGETS.focus.minW, h: WIDGETS.focus.minH }], openOnStart: false, density: 'compact', version: 2 })
    expect(sanitizeHomeLayout({ widgets: [] }).widgets).toEqual([])
    expect(sanitizeHomeLayout(null)).toEqual(defaultHomeLayout())
    // Only the start choice saved: default widgets, the choice kept.
    expect(sanitizeHomeLayout({ openOnStart: false })).toEqual({ ...defaultHomeLayout(), openOnStart: false })
  })

  it('moves a widget into the place of the one it is dropped on', () => {
    const layout = sanitizeHomeLayout({ widgets: [{ id: 'brief' }, { id: 'needs' }, { id: 'todo' }, { id: 'prs' }] })
    expect(ids(moveWidget(layout, 'brief', 2))).toEqual(['needs', 'todo', 'brief', 'prs'])
    expect(ids(moveWidget(layout, 'prs', 0))).toEqual(['prs', 'brief', 'needs', 'todo'])
    expect(ids(moveWidget(layout, 'prs', 99))).toEqual(['brief', 'needs', 'todo', 'prs'])
    expect(moveWidget(layout, 'usage', 0)).toBe(layout)
  })

  it('resizes within limits, removes, and puts a widget back where it was', () => {
    const layout = sanitizeHomeLayout({ widgets: [{ id: 'brief', w: 12, h: 2 }, { id: 'todo', w: 6, h: 5 }, { id: 'week', w: 6, h: 5 }] })
    expect(resizeWidget(layout, 'todo', 4, 3).widgets[1]).toEqual({ id: 'todo', w: 4, h: 3 })
    expect(resizeWidget(layout, 'todo', 1, 1).widgets[1]).toEqual({ id: 'todo', w: WIDGETS.todo.minW, h: WIDGETS.todo.minH })
    expect(resizeWidget(layout, 'todo', 40, 40).widgets[1]).toEqual({ id: 'todo', w: GRID_COLUMNS, h: MAX_ROWS })
    const removed = removeWidget(layout, 'todo')
    expect(ids(removed)).toEqual(['brief', 'week'])
    expect(hiddenWidgets(removed)).toContain('todo')
    expect(addWidget(removed, 'todo', 1, { w: 6, h: 5 }).widgets[1]).toEqual({ id: 'todo', w: 6, h: 5 })
    expect(addWidget(removed, 'todo').widgets.at(-1)).toEqual({ id: 'todo', w: WIDGETS.todo.w, h: WIDGETS.todo.h })
    expect(addWidget(layout, 'todo')).toBe(layout)
  })

  it('applies presets and scales widths on narrower grids', () => {
    expect(ids(applyPreset(defaultHomeLayout(), 'review'))).toEqual(['brief', 'prs', 'needs', 'recap', 'resume'])
    expect(applyPreset(defaultHomeLayout(), 'nope')).toEqual(defaultHomeLayout())
    expect([spanFor(8, 12), spanFor(8, 6), spanFor(3, 6), spanFor(1, 6), spanFor(12, 1)]).toEqual([8, 4, 2, 1, 1])
  })

  it('is part of the settings, sanitized on load', () => {
    expect(defaultSettings().homeLayout).toEqual(defaultHomeLayout())
    const settings = migrateSettings({ version: 2, projects: [{ id: 'p', name: 'P', folder: 'C:/p' }], homeLayout: { widgets: [{ id: 'todo' }], openOnStart: false },
      homeTodos: [{ id: 'a', text: 'Ship', projectId: 'p' }, { id: 'b', text: 'Other', projectId: 'gone' }] })
    expect(settings.homeLayout).toEqual({ widgets: [{ id: 'todo', w: WIDGETS.todo.w, h: WIDGETS.todo.h }], openOnStart: false, density: 'comfortable', version: 2 })
    expect(settings.homeTodos.map(todo => [todo.id, todo.projectId])).toEqual([['a', 'p'], ['b', null]])
  })
})

describe('home to-dos', () => {
  const projects = new Set(['p'])

  it('keeps valid to-dos and drops broken ones', () => {
    expect(sanitizeHomeTodos([{ id: 'a', text: '  Write tests  ', done: true, projectId: 'p', createdAt: 5 }, { id: 'a', text: 'dup' }, { id: 'b', text: '   ' }, { text: 'no id' }, 7], projects))
      .toEqual([{ id: 'a', text: 'Write tests', done: true, projectId: 'p', createdAt: 5 }])
    expect(sanitizeHomeTodos('nope', projects)).toEqual([])
  })

  it('adds at the top, toggles, removes and clears done', () => {
    let todos = addHomeTodo([], 'first', null, '1', 1)
    todos = addHomeTodo(todos, ' second ', 'p', '2', 2)
    expect(addHomeTodo(todos, '   ', null, '3', 3)).toEqual(todos)
    expect(todos.map(todo => todo.text)).toEqual(['second', 'first'])
    todos = toggleHomeTodo(todos, '1')
    expect(todos.find(todo => todo.id === '1')?.done).toBe(true)
    expect(clearDoneHomeTodos(todos).map(todo => todo.id)).toEqual(['2'])
    expect(removeHomeTodo(todos, '2').map(todo => todo.id)).toEqual(['1'])
  })

  it('reorders by index, clamped', () => {
    const todos = ['a', 'b', 'c'].map((id, i) => ({ id, text: id, done: false, projectId: null, createdAt: i }))
    expect(moveHomeTodo(todos, 'a', 2).map(todo => todo.id)).toEqual(['b', 'c', 'a'])
    expect(moveHomeTodo(todos, 'c', -5).map(todo => todo.id)).toEqual(['c', 'a', 'b'])
    expect(moveHomeTodo(todos, 'x', 0)).toEqual(todos)
  })
})

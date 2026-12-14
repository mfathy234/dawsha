import { describe, expect, it } from 'vitest'
import { addWidget, defaultHomeLayout, hiddenWidgets, moveWidget, removeWidget, resizeWidget, sanitizeHomeLayout, WIDGET_IDS } from '../../src/shared/homeLayout'
import { addHomeTodo, clearDoneHomeTodos, moveHomeTodo, removeHomeTodo, sanitizeHomeTodos, toggleHomeTodo } from '../../src/shared/homeTodos'
import { defaultSettings, migrateSettings } from '../../src/shared/settingsSchema'

const ids = (layout: { widgets: { id: string }[] }): string[] => layout.widgets.map(widget => widget.id)

describe('home layout', () => {
  it('starts with every widget, opening on start', () => {
    const layout = defaultHomeLayout()
    expect(new Set(ids(layout))).toEqual(new Set(WIDGET_IDS))
    expect(layout.openOnStart).toBe(true)
    expect(hiddenWidgets(layout)).toEqual([])
  })

  it('drops unknown and repeated widgets, fixes bad sizes, keeps an emptied dashboard empty', () => {
    const layout = sanitizeHomeLayout({ widgets: [{ id: 'todo', size: 'l' }, { id: 'todo', size: 's' }, { id: 'nope' }, { id: 'prs', size: 'huge' }, 'x'], openOnStart: false })
    expect(layout).toEqual({ widgets: [{ id: 'todo', size: 'l' }, { id: 'prs', size: 'm' }], openOnStart: false })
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

  it('resizes, removes and adds back', () => {
    const layout = sanitizeHomeLayout({ widgets: [{ id: 'brief', size: 'w' }, { id: 'todo', size: 'm' }] })
    expect(resizeWidget(layout, 'todo', 's').widgets[1]).toEqual({ id: 'todo', size: 's' })
    const removed = removeWidget(layout, 'todo')
    expect(ids(removed)).toEqual(['brief'])
    expect(hiddenWidgets(removed)).toContain('todo')
    expect(addWidget(removed, 'todo').widgets.at(-1)).toEqual({ id: 'todo', size: 'm' })
    expect(addWidget(layout, 'todo')).toBe(layout)
  })

  it('is part of the settings, sanitized on load', () => {
    expect(defaultSettings().homeLayout).toEqual(defaultHomeLayout())
    const settings = migrateSettings({ version: 2, projects: [{ id: 'p', name: 'P', folder: 'C:/p' }], homeLayout: { widgets: [{ id: 'todo' }], openOnStart: false },
      homeTodos: [{ id: 'a', text: 'Ship', projectId: 'p' }, { id: 'b', text: 'Other', projectId: 'gone' }] })
    expect(settings.homeLayout).toEqual({ widgets: [{ id: 'todo', size: 'm' }], openOnStart: false })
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

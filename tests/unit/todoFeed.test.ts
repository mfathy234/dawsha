import { describe, expect, it } from 'vitest'
import type { InventoryPlan } from '../../src/shared/chatInventory'
import { applyTodoChanges, diffTodoFeed, isAllDone, planTodos, sameProgress, todoChipText, todoDisplay, todoProgress, todoTooltip, type TodoProgress } from '../../src/shared/todoFeed'

const plan = (...steps: InventoryPlan['steps']): InventoryPlan => ({ title: '', steps, updatedAt: 0 })
const step = (text: string, status: InventoryPlan['steps'][number]['status'], active?: string) => ({ text, status, ...(active ? { active } : {}) })

describe('todoProgress', () => {
  it('is null without steps', () => {
    expect(todoProgress(plan(), 5)).toBeNull()
  })

  it('counts done steps and names the one running in its present tense', () => {
    const value = todoProgress(plan(step('Find it', 'completed'), step('Run tests', 'in_progress', 'Running tests'), step('Ship', 'pending')), 99) as TodoProgress
    expect(value).toMatchObject({ done: 1, total: 3, current: 'Running tests', logAt: 99, running: { key: '1:Run tests', label: 'Running tests' } })
  })

  it('names the first step not done when none runs, and nothing when all are done', () => {
    expect(todoProgress(plan(step('A', 'completed'), step('B', 'pending')), 0)?.current).toBe('B')
    const all = todoProgress(plan(step('A', 'completed')), 0) as TodoProgress
    expect(all.current).toBe('')
    expect(all.running).toBeNull()
    expect(isAllDone(all)).toBe(true)
    expect(isAllDone(null)).toBe(false)
  })
})

describe('todo text', () => {
  const running = todoDisplay(todoProgress(plan(step('A', 'completed'), step('Run tests', 'in_progress', 'Running tests'), step('C', 'pending')), 0) as TodoProgress)

  it('writes the chip as 3/7 and the tooltip with the current step', () => {
    expect(todoChipText(running)).toBe('1/3')
    expect(todoTooltip(running)).toBe('Running tests · 1 of 3 done')
    expect(running.percent).toBe(33)
  })

  it('says all steps done for a finished list', () => {
    const done = todoDisplay(todoProgress(plan(step('A', 'completed'), step('B', 'completed')), 0) as TodoProgress)
    expect(done.complete).toBe(true)
    expect(todoTooltip(done)).toBe('All 2 steps done')
  })

  it('leaves out the step when there is none to name', () => {
    expect(todoTooltip({ done: 0, total: 2, percent: 0, current: '', complete: false })).toBe('0 of 2 done')
  })
})

describe('feed changes', () => {
  const a = todoProgress(plan(step('A', 'in_progress')), 10) as TodoProgress
  const b = todoProgress(plan(step('A', 'completed')), 20) as TodoProgress

  it('compares progress by value', () => {
    expect(sameProgress(a, { ...a })).toBe(true)
    expect(sameProgress(a, b)).toBe(false)
    expect(sameProgress(null, null)).toBe(true)
    expect(sameProgress(a, null)).toBe(false)
  })

  it('reports only what changed: a new list, a vanished one and a gone pane', () => {
    const before = new Map<string, TodoProgress | null>([['p1', a], ['p2', a], ['p3', a], ['p4', null]])
    const after = new Map<string, TodoProgress | null>([['p1', a], ['p2', b], ['p3', null], ['p5', b], ['p6', null]])
    expect(diffTodoFeed(before, after)).toEqual([{ paneId: 'p2', progress: b }, { paneId: 'p3', progress: null }, { paneId: 'p5', progress: b }, { paneId: 'p6', progress: null }])
  })

  it('reports a pane that is no longer watched', () => {
    expect(diffTodoFeed(new Map([['p', a]]), new Map())).toEqual([{ paneId: 'p', progress: null }])
  })

  it('reports a moved log time, which a stall check needs', () => {
    expect(diffTodoFeed(new Map([['p', a]]), new Map([['p', { ...a, logAt: 11 }]]))).toHaveLength(1)
  })

  it('reports nothing for an unchanged feed', () => {
    expect(diffTodoFeed(new Map([['p', a]]), new Map([['p', { ...a }]]))).toEqual([])
  })

  it('applies changes without touching the map it was given', () => {
    const held = new Map<string, TodoProgress>([['p1', a], ['p2', a]])
    const next = applyTodoChanges(held, [{ paneId: 'p1', progress: b }, { paneId: 'p2', progress: null }, { paneId: 'p3', progress: a }])
    expect([...next.keys()]).toEqual(['p1', 'p3'])
    expect(next.get('p1')).toBe(b)
    expect(held.size).toBe(2)
    expect(held.get('p1')).toBe(a)
  })
})

describe('to-do notification settings', () => {
  it('default to on and stay on unless switched off', async () => {
    const { defaultSettings, migrateSettings } = await import('../../src/shared/settingsSchema')
    expect(defaultSettings()).toMatchObject({ notifyTodoDone: true, notifyTodoStuck: true })
    expect(migrateSettings({}).notifyTodoDone).toBe(true)
    expect(migrateSettings({ notifyTodoDone: false, notifyTodoStuck: false })).toMatchObject({ notifyTodoDone: false, notifyTodoStuck: false })
  })
})

describe('plan steps in the feed', () => {
  it('carries each step with its status, so the Plan tab can list a TaskCreate list', () => {
    const value = todoProgress(plan(step('Find it', 'completed'), step('Run tests', 'in_progress', 'Running tests')), 0) as TodoProgress
    expect(value.steps).toEqual([
      { text: 'Find it', status: 'completed' },
      { text: 'Run tests', status: 'in_progress' }
    ])
  })

  it('names a step by its active form only when it has no text', () => {
    const value = todoProgress(plan(step('', 'pending', 'Shipping')), 0) as TodoProgress
    expect(value.steps).toEqual([{ text: 'Shipping', status: 'pending' }])
  })

  it('sees a renamed step as a change even when the counts stay the same', () => {
    const before = todoProgress(plan(step('A', 'pending'), step('B', 'pending')), 1) as TodoProgress
    const after = todoProgress(plan(step('A', 'pending'), step('C', 'pending')), 1) as TodoProgress
    expect(sameProgress(before, after)).toBe(false)
  })

  it('prefers the chat list and falls back to the feed', () => {
    const feed = todoProgress(plan(step('From feed', 'pending')), 0)
    const chat = [{ text: 'From chat', status: 'pending' as const }]
    expect(planTodos(chat, feed)).toEqual(chat)
    expect(planTodos([], feed)).toEqual([{ text: 'From feed', status: 'pending' }])
    expect(planTodos([], null)).toEqual([])
  })
})

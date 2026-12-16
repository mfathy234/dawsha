import { describe, expect, it } from 'vitest'
import { duration, milestoneLabel, milestones, nextAction, prerequisiteText, taskKey, taskWord } from '../../src/renderer/missionBoard'
import type { MissionView } from '../../src/shared/missions'

const task = (id: string, milestone: string, needs: string[] = [], minutes = 30) =>
  ({ id, title: id, milestone, repo: 'r', paths: ['p'], needs, tests: ['t'], minutes, quota: 5 })
const progress = (state: string, active = false, orphaned = false) => ({ state, attempts: 0, active, orphaned })
const view = (status: MissionView['status'], states: ReturnType<typeof progress>[], waiting?: string): MissionView => ({
  id: 'm', revision: 1, status, waiting, events: [],
  plan: {
    title: 'T', constraints: 'c', reserve: 10, retries: 1, parallel: 2, autonomy: 'step',
    workers: [{ id: 'a', provider: 'claude' }, { id: 'b', provider: 'codex' }],
    tasks: [task('t0', '0. Ref', [], 240), task('t1', '1. Risk', ['t0']), task('t2', '1. Risk', ['t0']), task('t3', '2. Daily', ['t1', 't2'], 90)]
  },
  tasks: states
})

describe('mission board view model', () => {
  const running = view('running', [progress('done'), progress('queued', true), progress('review'), progress('queued')])

  it('groups tasks by milestone in plan order with progress and time', () => {
    const groups = milestones(running)
    expect(groups.map(g => g.name)).toEqual(['0. Ref', '1. Risk', '2. Daily'])
    expect(groups[1].indexes).toEqual([1, 2])
    expect(groups[1].segments).toEqual({ done: 0, review: 1, work: 1, failed: 0 })
    expect(groups[2].minutes).toBe(90)
    expect(milestoneLabel('1. Risk')).toBe('Risk')
    expect(milestoneLabel('Risk')).toBe('Risk')
  })

  it('writes prerequisites in words', () => {
    expect(prerequisiteText(running, 0)).toBe('No prerequisites')
    expect(prerequisiteText(running, 1)).toBe('After t0, all done')
    expect(prerequisiteText(running, 3)).toBe('After t1, t2')
    const partial = view('running', [progress('done'), progress('done'), progress('queued', true), progress('queued')])
    expect(prerequisiteText(partial, 3)).toBe('After t1, t2, waiting for t2')
  })

  it('names task states', () => {
    expect(taskKey(running, 1)).toBe('work')
    expect([0, 1, 2, 3].map(i => taskWord(running, i))).toEqual(['Done', 'Working', 'In review', 'Waiting'])
    expect(taskWord(view('draft', [progress('queued'), progress('queued'), progress('queued'), progress('queued')]), 0)).toBe('Not started')
    expect(taskWord(view('running', [progress('done'), progress('queued'), progress('queued'), progress('queued')]), 1)).toBe('Ready')
    expect(taskWord(view('running', [progress('done'), progress('queued', false, true), progress('queued'), progress('queued')]), 1)).toBe('Interrupted')
  })

  it('formats durations', () => {
    expect([30, 60, 90, 240].map(duration)).toEqual(['30 min', '1 h', '1.5 h', '4 h'])
  })

  it('explains the next action', () => {
    expect(nextAction(running)).toBeNull()
    expect(nextAction(view('draft', [progress('queued'), progress('queued'), progress('queued'), progress('queued')]))?.text).toMatch(/approval/)
    const failed = view('paused', [progress('done'), progress('failed'), progress('done'), progress('queued')])
    expect(nextAction(failed)).toEqual({ text: 'Paused after t1 failed. Retry it, or hand it to another worker.', bad: true })
  })
})

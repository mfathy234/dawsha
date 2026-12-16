import { describe, expect, it } from 'vitest'
import type { Plan } from '../../src/shared/missions'
import { MissionStore } from '../../src/main/missions/store'
import { keepLineEndings } from '../../src/main/missions/runner'

const plan: Plan = {
  title: 'Demo', constraints: 'Offline',
  tasks: [{ id: 'a', title: 'a', milestone: 'Core', repo: '/repo', paths: ['src'], needs: [], tests: ['unit'], minutes: 30, quota: 10 }],
  workers: [{ id: 'one', provider: 'claude' }, { id: 'two', provider: 'claude' }],
  reserve: 20, retries: 0, parallel: 1, autonomy: 'continuous'
}
const limits = () => ({ claude: { at: 100, windows: [{ key: 'week', label: 'Weekly', percent: 10, resetsAt: 5000000 }] } })

function reviewing(): { s: MissionStore; id: string; token: string } {
  const s = new MissionStore(':memory:')
  const id = s.create(plan)
  s.approve(id, 0)
  const work = s.claim(id, limits(), 100)!
  s.checkpoint(id, work.token, 'a'.repeat(40))
  s.finish(id, work.token, 'passed', 100)
  return { s, id, token: s.claim(id, limits(), 101)!.token }
}

describe('mission recovery', () => {
  it('keeps the task in review when the reviewer could not run, and pauses without feedback for the worker', () => {
    const { s, id, token } = reviewing()
    s.finish(id, token, 'unavailable', 102, 'Reviewer unavailable')
    expect(s.list()[0].tasks[0]).toMatchObject({ state: 'review', checkpoint: 'a'.repeat(40) })
    expect(s.read(id).status).toBe('paused')
    expect(s.read(id).progress[0].feedback).toBeUndefined()
    s.close()
  })

  it('does not spend a work attempt when the worker could not run', () => {
    const s = new MissionStore(':memory:')
    const id = s.create(plan)
    s.approve(id, 0)
    s.finish(id, s.claim(id, limits(), 100)!.token, 'unavailable', 101, 'Worker unavailable')
    expect(s.read(id).progress[0]).toMatchObject({ state: 'queued', attempts: 0 })
    s.close()
  })

  it('puts an interrupted review back in review, not back to work', () => {
    const { s, id, token } = reviewing()
    s.pause(id)
    s.recover(id, token, 103)
    expect(s.list()[0].tasks[0]).toMatchObject({ state: 'review' })
    s.close()
  })
})

describe('keepLineEndings', () => {
  it('keeps CRLF for a CRLF file and leaves LF files alone', () => {
    expect(keepLineEndings('a\r\nb\r\n', 'a\nc\n')).toBe('a\r\nc\r\n')
    expect(keepLineEndings('a\r\nb\r\n', 'a\r\nc\n')).toBe('a\r\nc\r\n')
    expect(keepLineEndings('a\nb\n', 'a\nc\n')).toBe('a\nc\n')
    expect(keepLineEndings(null, 'new\n')).toBe('new\n')
  })
})

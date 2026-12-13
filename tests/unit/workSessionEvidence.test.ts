import { expect, it } from 'vitest'
import { sessionEvidence } from '../../src/shared/sessionDetail'

const lines = (...records: unknown[]) => records.map(r => JSON.stringify(r)).join('\n')
it('reads Claude branch and actual activity bounds, ignoring file modification time', () => {
  expect(sessionEvidence('claude', lines(
    { type: 'user', timestamp: '2026-10-16T10:00:00Z', gitBranch: 'feature/26412-stock' },
    { type: 'assistant', timestamp: '2026-10-16T11:00:00Z', gitBranch: 'fix/18550' },
    { type: 'summary', timestamp: 'bad' }
  ))).toMatchObject({ branch: 'fix/18550', startedAt: Date.parse('2026-10-16T10:00:00Z'), endedAt: Date.parse('2026-10-16T11:00:00Z') })
})
it('reads Codex rollout git metadata and activity timestamps', () => {
  expect(sessionEvidence('codex', lines(
    { type: 'session_meta', payload: { timestamp: '2026-10-16T10:00:00Z', git: { branch: 'feat/123' } } },
    { type: 'event_msg', timestamp: '2026-10-16T11:00:00Z', payload: { type: 'agent_message' } }
  ))).toMatchObject({ branch: 'feat/123', startedAt: Date.parse('2026-10-16T10:00:00Z'), endedAt: Date.parse('2026-10-16T11:00:00Z') })
})
it('ignores unparseable records without inventing a branch', () => {
  expect(sessionEvidence('claude', 'garbage\n{}')).toEqual({ branch: null })
})

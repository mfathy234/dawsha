import { describe, expect, it } from 'vitest'
import { BOARD_BUILD, firstName, linkedPrState, reviewerBrief, reviewRequestedOfMe, workShortLabel, workTone } from '../../src/shared/boardText'
import { foldNotices } from '../../src/shared/boardNotice'

describe('reviewerBrief', () => {
  it('uses first names and leaves your own pending review to the chip', () => {
    expect(reviewerBrief([
      { name: 'Omar Nabil', vote: 'approve' }, { name: 'Lina Farid', vote: 'waiting' }, { name: 'Karim Saad', vote: 'waiting' },
      { name: 'Hana Ali', vote: 'waiting' }, { name: 'Sam Hill', vote: 'waiting', isMe: true }
    ])).toEqual(['Omar approved', 'waiting on Lina, Karim and Hana'])
  })
  it('says what blocks the pull request first', () => {
    expect(reviewerBrief([{ name: 'Maya K', vote: 'approve' }, { name: 'Alex P', vote: 'requestChanges' }])).toEqual(['Alex asked for changes', 'Maya approved'])
    expect(reviewerBrief([])).toEqual([])
  })
})

describe('board labels', () => {
  it('knows when your review is requested', () => {
    expect(reviewRequestedOfMe({ waitingOnMe: true, reviewers: [] })).toBe(true)
    expect(reviewRequestedOfMe({ waitingOnMe: false, reviewers: [{ name: 'Me', vote: 'waiting', isMe: true }] })).toBe(true)
    expect(reviewRequestedOfMe({ waitingOnMe: false, reviewers: [{ name: 'Me', vote: 'approve', isMe: true }] })).toBe(false)
  })
  it('words the build and the work type', () => {
    expect(BOARD_BUILD.unknown.label).toBe('No build')
    expect(BOARD_BUILD.passed.tone).toBe('ok')
    expect(workShortLabel('User Story', 412)).toBe('Story 412')
    expect(workShortLabel(undefined, 412)).toBe('#412')
    expect([workTone('User Story'), workTone('Bug'), workTone('Task'), workTone('Epic'), workTone(undefined)]).toEqual(['story', 'bug', 'task', 'other', 'other'])
    expect(firstName('  Sara  Adel')).toBe('Sara')
    expect(linkedPrState({ id: 7 }, { pipeline: 'passed' })).toBe('PR #7 in review')
    expect(linkedPrState({ id: 7 }, { pipeline: 'failed' })).toBe('PR #7, build failed')
    expect(linkedPrState({ id: 7 }, undefined)).toBe('PR #7')
  })
})

describe('foldNotices', () => {
  const perm = ['Pull requests unavailable. Missing Code read permission.', 'Deployment repositories unavailable. Missing Code read permission.']
  it('folds one project into one sentence', () => {
    expect(foldNotices([{ name: 'Customers', notices: perm }])).toEqual({
      lead: "1 project can't be read.", detail: 'Customers needs Code read permission for pull requests and deployments.', others: []
    })
  })
  it('groups projects that miss the same permission', () => {
    const folded = foldNotices([{ name: 'A', notices: perm }, { name: 'B', notices: perm }, { name: 'C', notices: ['Builds unavailable. Missing Build read permission.'] }])
    expect(folded.lead).toBe("3 projects can't be read.")
    expect(folded.detail).toBe('A and B need Code read permission for pull requests and deployments. C needs Build read permission for builds.')
  })
  it('keeps other notices in their own words', () => {
    const folded = foldNotices([{ name: 'A', notices: ['Work items unavailable. Check Connected accounts and try again.'] }])
    expect(folded).toEqual({ lead: '', detail: '', others: ['A: Work items unavailable. Check Connected accounts and try again.'] })
  })
})

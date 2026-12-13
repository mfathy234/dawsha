import { describe, expect, it } from 'vitest'
import { diffStats, initials, joinNames, plural, reviewerSentence, splitPath } from '../../src/shared/reviewText'

describe('joinNames', () => {
  it('joins names the way people write them', () => {
    expect(joinNames([])).toBe('')
    expect(joinNames(['Ana'])).toBe('Ana')
    expect(joinNames(['Ana', 'Ben'])).toBe('Ana and Ben')
    expect(joinNames(['Ana', 'Ben', 'Cy'])).toBe('Ana, Ben and Cy')
    expect(joinNames(['Ana', 'Ben', 'Cy', 'Di'])).toBe('Ana, Ben and 2 others')
  })
})

describe('reviewerSentence', () => {
  it('says who is still waiting', () => {
    expect(reviewerSentence([
      { name: 'Muhammed Fathy', vote: 'waiting' }, { name: 'Nader Moustafa', vote: 'waiting' },
      { name: 'Maha Muhammed', vote: 'waiting' }, { name: 'Ahmed kamal', vote: 'waiting' }
    ])).toBe('Waiting on Muhammed Fathy, Nader Moustafa and 2 others')
  })

  it('puts requested changes first and names you', () => {
    expect(reviewerSentence([
      { name: 'Maha', vote: 'approve' }, { name: 'Sam', vote: 'requestChanges' }, { name: 'Me', vote: 'waiting', isMe: true }
    ])).toBe('Your review is requested · Sam asked for changes · Maha approved')
  })

  it('handles no reviewers', () => {
    expect(reviewerSentence([])).toBe('No reviewers yet')
  })
})

describe('diff helpers', () => {
  it('counts added and removed lines, not the file headers', () => {
    expect(diffStats('--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@\n ctx\n-old\n+new\n+more')).toEqual({ added: 2, removed: 1 })
  })

  it('splits a path into name and folder', () => {
    expect(splitPath('Src/Api/Dto.cs')).toEqual({ name: 'Dto.cs', dir: 'Src/Api' })
    expect(splitPath('README.md')).toEqual({ name: 'README.md', dir: '' })
  })

  it('makes initials and plurals', () => {
    expect(initials('Nader Moustafa')).toBe('NM')
    expect(initials('octocat')).toBe('O')
    expect(initials('  ')).toBe('?')
    expect(plural(1, 'file')).toBe('1 file')
    expect(plural(4, 'file')).toBe('4 files')
    expect(plural(2, 'reply', 'replies')).toBe('2 replies')
  })
})

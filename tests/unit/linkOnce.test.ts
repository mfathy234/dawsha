import { describe, expect, it } from 'vitest'
import { linkOnce } from '../../src/shared/linkOnce'

describe('linkOnce', () => {
  it('opens a link once when two handlers report the same click', () => {
    let now = 1000
    const opened: string[] = []
    const open = linkOnce((url: string) => opened.push(url), () => now)
    open('https://a.test/x')
    open('https://a.test/x')
    expect(opened).toEqual(['https://a.test/x'])
  })
  it('opens the same link again on a later click, and a different link at once', () => {
    let now = 1000
    const opened: string[] = []
    const open = linkOnce((url: string) => opened.push(url), () => now)
    open('https://a.test/x')
    open('https://b.test/y')
    now += 600
    open('https://a.test/x')
    expect(opened).toEqual(['https://a.test/x', 'https://b.test/y', 'https://a.test/x'])
  })
})

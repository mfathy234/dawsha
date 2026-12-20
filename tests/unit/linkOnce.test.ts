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
  it('opens once when the two handlers report slightly different URLs for one click', () => {
    let now = 1000
    const opened: string[] = []
    const open = linkOnce((url: string) => opened.push(url), () => now)
    // The OSC 8 target and the text the web-links addon matched can differ (a trailing slash, a wrapped line).
    open('https://a.test/x/')
    now += 5
    open('https://a.test/x')
    expect(opened).toEqual(['https://a.test/x/'])
  })
  it('opens a link again on a later click', () => {
    let now = 1000
    const opened: string[] = []
    const open = linkOnce((url: string) => opened.push(url), () => now)
    open('https://a.test/x')
    now += 600
    open('https://a.test/x')
    now += 600
    open('https://b.test/y')
    expect(opened).toEqual(['https://a.test/x', 'https://a.test/x', 'https://b.test/y'])
  })
})

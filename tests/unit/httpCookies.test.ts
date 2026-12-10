import { describe, expect, it } from 'vitest'
import { cookiesFor, mergeCookies } from '../../src/main/http/cookies'

const url = (text: string): URL => new URL(text)

describe('HTTP cookie jar', () => {
  it.each(['Domain=com', 'Domain=.org', 'Domain=co.uk', 'Domain=localhost', 'Domain=github.io', 'Domain=com.au'])('rejects %s', attribute => {
    const host = attribute.includes('localhost') ? 'http://localhost/' : attribute.endsWith('github.io') ? 'https://evil.github.io/' : attribute.endsWith('co.uk') ? 'https://a.co.uk/' : attribute.endsWith('com.au') ? 'https://a.com.au/' : attribute.endsWith('org') ? 'https://a.org/' : 'https://a.com/'
    expect(mergeCookies(url(host), [`sid=1; ${attribute}`], [])).toEqual([])
  })
  it('accepts a registrable parent domain and matches subdomains', () => {
    const jar = mergeCookies(url('https://api.example.com/'), ['sid=1; Domain=example.com'], [])
    expect(jar).toHaveLength(1)
    expect(jar[0].domain).toBe('.example.com')
    expect(cookiesFor(url('https://www.example.com/'), jar)).toBe('sid=1')
    expect(cookiesFor(url('https://evil.com/'), jar)).toBe('')
  })
  it('keeps host-only cookies without a Domain attribute', () => {
    expect(mergeCookies(url('http://localhost/'), ['sid=1'], [])).toHaveLength(1)
  })
  it('caps the jar at 500 cookies and evicts the oldest', () => {
    const headers = Array.from({ length: 520 }, (_, index) => `c${index}=v`)
    const jar = mergeCookies(url('https://example.com/'), headers, [])
    expect(jar).toHaveLength(500)
    expect(jar[0].name).toBe('c20')
    expect(jar.at(-1)?.name).toBe('c519')
    const again = mergeCookies(url('https://example.com/'), ['fresh=1'], jar)
    expect(again).toHaveLength(500)
    expect(again.some(cookie => cookie.name === 'c20')).toBe(false)
    expect(again.at(-1)?.name).toBe('fresh')
  })
})

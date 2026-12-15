import { describe, expect, it } from 'vitest'
import {
  MAX_CLIPS,
  MAX_CLIP_CHARS,
  MAX_TOTAL_CHARS,
  addClip,
  clearUnpinned,
  clipKind,
  clipName,
  clipTotal,
  looksSecret,
  removeClip,
  sanitizeClips,
  searchClips,
  togglePin,
  trimClips,
  type ClipEntry
} from '../../src/shared/clipboardHistory'

const clip = (id: string, text: string, at: number, pinned = false): ClipEntry => ({ id, text, at, pinned })

describe('secret filtering', () => {
  it.each([
    ['a JWT', 'eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U'],
    ['an OpenAI style key', 'sk-proj-abcdefghijklmnopqrstuvwxyz0123456789'],
    ['a GitHub token', 'ghp_abcdefghijklmnopqrstuvwxyz0123456789'],
    ['a GitHub fine-grained token', 'github_pat_11ABCDEFG0123456789_abcdefghijklmnop'],
    ['an AWS access key', 'AKIAIOSFODNN7EXAMPLE'],
    ['a Slack token', 'xoxb-123456789012-abcdefghijkl'],
    ['a private key block', '-----BEGIN RSA PRIVATE KEY-----\nMIIEow'],
    ['a bearer header', 'Authorization: Bearer abcdef1234567890abcdef'],
    ['a password assignment', 'DB_PASSWORD=hunter2hunter2'],
    ['a JSON password', '{"user":"a","password": "correct horse"}'],
    ['a token flag in a command', 'curl -H "token: abcd1234efgh"'],
    ['a connection string with a password', 'postgres://admin:s3cret@db.local:5432/shop'],
    ['a long hex digest', 'a'.repeat(20) + '0123456789abcdef0123'],
    ['a long mixed-case run', 'Zk3Pq9Lm2Xv8Nb7Wc5Yt4Rs6Hd1Jg0Fa9Eu'],
    ['a secret inside a longer note', 'deploy notes\nthe api_key = AbCd1234 stays here']
  ])('skips %s', (_name, text) => {
    expect(looksSecret(text)).toBe(true)
  })

  it.each([
    'npm run dev',
    'SELECT * FROM public.orders LIMIT 10;',
    'http://localhost:2007/swagger/v1/swagger.json',
    '{"id":10482,"status":"Paid"}',
    'C:\\Users\\someone\\Documents\\notes.txt',
    'src/renderer/components/notificationBell.ts',
    'Ask about the invoice token count next week',
    'a plain sentence with several words in it'
  ])('keeps %s', (text) => {
    expect(looksSecret(text)).toBe(false)
  })

  it('never records a secret, even when it is copied again', () => {
    const list = addClip([], 'ghp_abcdefghijklmnopqrstuvwxyz0123456789', 1, 'x')
    expect(list).toEqual([])
  })
})

describe('recording and capping', () => {
  it('puts the newest first and moves a repeated copy to the top, keeping its pin', () => {
    let list: readonly ClipEntry[] = [clip('a', 'one', 1, true), clip('b', 'two', 2)]
    list = addClip(list, 'one', 5, 'c')
    expect(list.map((c) => c.id)).toEqual(['a', 'b'])
    expect(list[0]).toMatchObject({ at: 5, pinned: true })
  })

  it('skips empty text, huge text and secrets, returning the same list', () => {
    const list = [clip('a', 'one', 1)]
    expect(addClip(list, '   ', 2, 'b')).toBe(list)
    expect(addClip(list, 'x'.repeat(MAX_CLIP_CHARS + 1), 2, 'b')).toBe(list)
  })

  it('keeps at most 100 clips and drops the oldest unpinned first', () => {
    let list: readonly ClipEntry[] = [clip('pinned', 'keep me', 0, true)]
    for (let i = 1; i <= MAX_CLIPS + 20; i += 1) list = addClip(list, `copy ${i}`, i, `id${i}`)
    expect(list).toHaveLength(MAX_CLIPS)
    expect(list.some((c) => c.id === 'pinned')).toBe(true)
    expect(list.some((c) => c.id === 'id1')).toBe(false)
    expect(list[0].id).toBe(`id${MAX_CLIPS + 20}`)
  })

  it('keeps the whole history under 1 MB', () => {
    let list: readonly ClipEntry[] = []
    for (let i = 0; i < 30; i += 1) list = addClip(list, `${i} `.padEnd(60_000, 'z'), i, `id${i}`)
    expect(clipTotal(list)).toBeLessThanOrEqual(MAX_TOTAL_CHARS)
    expect(list[0].id).toBe('id29')
  })

  it('drops pinned clips only when nothing else is left to drop', () => {
    const pinned = Array.from({ length: MAX_CLIPS + 2 }, (_, i) => clip(`p${i}`, `pinned ${i}`, i, true))
    const out = trimClips(pinned)
    expect(out).toHaveLength(MAX_CLIPS)
    expect(out.every((c) => c.pinned)).toBe(true)
  })
})

describe('searching and editing the list', () => {
  const list = [clip('a', 'SELECT * FROM orders', 3, true), clip('b', 'npm run dev', 2), clip('c', 'Select a Color', 1)]

  it('matches every word, ignoring case, and can show only pinned clips', () => {
    expect(searchClips(list, 'select', false).map((c) => c.id)).toEqual(['a', 'c'])
    expect(searchClips(list, 'select orders', false).map((c) => c.id)).toEqual(['a'])
    expect(searchClips(list, '', true).map((c) => c.id)).toEqual(['a'])
    expect(searchClips(list, 'nothing', false)).toEqual([])
  })

  it('pins, unpins, deletes one and clears all but the pinned ones', () => {
    expect(togglePin(list, 'b').find((c) => c.id === 'b')?.pinned).toBe(true)
    expect(togglePin(list, 'a').find((c) => c.id === 'a')?.pinned).toBe(false)
    expect(removeClip(list, 'b').map((c) => c.id)).toEqual(['a', 'c'])
    expect(clearUnpinned(list).map((c) => c.id)).toEqual(['a'])
    expect(list).toHaveLength(3)
  })

  it('names a clip by its first line, cut', () => {
    expect(clipName('npm run dev')).toBe('npm run dev')
    expect(clipName('first line\nsecond')).toBe('first line')
    expect(clipName('x'.repeat(80))).toHaveLength(40)
  })
})

describe('kinds and loading', () => {
  it('labels clips like the mockup', () => {
    expect(clipKind('SELECT * FROM public.orders LIMIT 10;')).toBe('SQL')
    expect(clipKind('http://localhost:2007/swagger.json')).toBe('URL')
    expect(clipKind('{"id":1}')).toBe('JSON')
    expect(clipKind('npm run dev')).toBe('Command')
    expect(clipKind('C:\\work\\notes.txt')).toBe('Path')
    expect(clipKind('hello there')).toBe('Text')
  })

  it('drops bad records and anything secret when reading the file', () => {
    const loaded = sanitizeClips([
      { id: 'a', text: 'fine', at: 2, pinned: true },
      { id: 'a', text: 'duplicate id', at: 1 },
      { id: 'b', text: 'ghp_abcdefghijklmnopqrstuvwxyz0123456789', at: 3 },
      { id: 'c', text: '', at: 1 },
      { text: 'no id', at: 1 },
      null
    ])
    expect(loaded).toEqual([{ id: 'a', text: 'fine', at: 2, pinned: true }])
    expect(sanitizeClips('nope')).toEqual([])
  })
})

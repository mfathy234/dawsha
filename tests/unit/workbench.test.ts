import { describe, expect, it, vi } from 'vitest'
import { hasDiskConflictHandler, offerDiskConflict, onDiskConflict, type DiskConflict } from '../../src/renderer/files/diskConflict'
import { EXPLORER_WIDTH, INSPECTOR_WIDTH, defaultLayout, parseLayout } from '../../src/shared/filesLayout'
import { decodeBytes, encodeText } from '../../src/main/textEncoding'
import { encodingLabel, isKnownEncoding } from '../../src/shared/textEncodings'

const conflict: DiskConflict = { folder: 'f', path: 'a.ts', mine: 'm', theirs: 't', base: 'b', resolve: () => undefined }

describe('disk conflict hand-off', () => {
  it('offers the conflict to every registered handler until it is unsubscribed', () => {
    expect(hasDiskConflictHandler()).toBe(false)
    const first = vi.fn()
    const second = vi.fn()
    const stopFirst = onDiskConflict(first)
    const stopSecond = onDiskConflict(second)
    expect(hasDiskConflictHandler()).toBe(true)
    offerDiskConflict(conflict)
    expect(first).toHaveBeenCalledWith(conflict)
    expect(second).toHaveBeenCalledWith(conflict)
    stopFirst()
    offerDiskConflict(conflict)
    expect(first).toHaveBeenCalledTimes(1)
    expect(second).toHaveBeenCalledTimes(2)
    stopSecond()
    expect(hasDiskConflictHandler()).toBe(false)
  })
})

describe('Files layout widths and rail', () => {
  it('keeps column widths inside their range and falls back for junk', () => {
    const layout = parseLayout({ widths: { explorer: 5000, inspector: 10 }, rail: 'search' })
    expect(layout.widths).toEqual({ explorer: EXPLORER_WIDTH.max, inspector: INSPECTOR_WIDTH.min })
    expect(layout.rail).toBe('search')
    expect(parseLayout({ widths: { explorer: 'wide', inspector: NaN }, rail: 7 })).toMatchObject({ widths: defaultLayout().widths, rail: 'files' })
    expect(parseLayout(null).widths).toEqual(defaultLayout().widths)
  })
})

describe('text encodings', () => {
  it('is strict about UTF-8 and lossless through the offered encodings', async () => {
    expect(await decodeBytes(Buffer.from([0x63, 0xe9]))).toEqual({ ok: false, reason: 'encoding' })
    expect(await decodeBytes(Buffer.from([0x00, 0x01]))).toEqual({ ok: false, reason: 'binary' })
    for (const id of ['windows-1252', 'windows-1256', 'windows-1251', 'shift_jis', 'gbk', 'big5', 'euc-kr', 'utf16le', 'utf16be']) {
      const text = id === 'windows-1256' ? 'مرحبا\n' : id === 'windows-1251' ? 'привет\n' : id === 'shift_jis' ? 'こんにちは\n' : id === 'gbk' || id === 'big5' ? '你好\n' : id === 'euc-kr' ? '안녕\n' : 'café\n'
      const bytes = await encodeText(text, id)
      expect(await decodeBytes(bytes, id)).toEqual({ ok: true, text })
    }
    expect(isKnownEncoding('windows-1252')).toBe(true)
    expect(isKnownEncoding('rot13')).toBe(false)
    expect(encodingLabel('windows-1256')).toMatch(/Arabic/)
  })

  it('refuses an encoding it was not offered instead of guessing', async () => {
    expect(await decodeBytes(Buffer.from('abc'), 'rot13')).toEqual({ ok: false, reason: 'encoding' })
    expect((await encodeText('abc', 'rot13')).toString('utf8')).toBe('abc')
  })
})

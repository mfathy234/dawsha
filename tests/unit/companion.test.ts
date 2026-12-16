import { describe, expect, it } from 'vitest'
import { DEFAULT_COMPANION, moodFor, sanitizeCompanion, SLEEP_AFTER_MS } from '../../src/shared/companion'

describe('companion', () => {
  it('is off until turned on and keeps only known choices', () => {
    expect(sanitizeCompanion(undefined)).toEqual(DEFAULT_COMPANION)
    expect(DEFAULT_COMPANION.enabled).toBe(false)
    expect(sanitizeCompanion({ enabled: true, palette: 'lilac', accessory: 'cap', size: 'large', sound: true, reacts: false, x: 3 }))
      .toEqual({ enabled: true, palette: 'lilac', accessory: 'cap', size: 'large', sound: true, reacts: false, x: 1 })
    expect(sanitizeCompanion({ palette: 'neon', accessory: 'crown', size: 'huge', x: Number.NaN })).toEqual(DEFAULT_COMPANION)
  })

  it('waits before it works, works before it rests, and sleeps after a quiet while', () => {
    const now = 10 * SLEEP_AFTER_MS
    expect(moodFor([{ id: 'a', busy: true, needsYou: false }, { id: 'b', busy: false, needsYou: true }], now, now)).toBe('waiting')
    expect(moodFor([{ id: 'a', busy: true, needsYou: false }], now, now)).toBe('working')
    expect(moodFor([{ id: 'a', busy: false, needsYou: false }], now - 1000, now)).toBe('idle')
    expect(moodFor([], now - SLEEP_AFTER_MS, now)).toBe('sleeping')
  })
})

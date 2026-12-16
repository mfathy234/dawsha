import { describe, expect, it } from 'vitest'
import { DEFAULT_COMPANION, companionCursorPosition, moodFor, normalizeCompanionPoint, positionCompanion, sanitizeCompanion, SLEEP_AFTER_MS } from '../../src/shared/companion'

describe('companion', () => {
  it('is off until turned on and keeps only known choices', () => {
    expect(sanitizeCompanion(undefined)).toEqual(DEFAULT_COMPANION)
    expect(DEFAULT_COMPANION.enabled).toBe(false)
    expect(sanitizeCompanion({ enabled: true, palette: 'lilac', accessory: 'cap', size: 'large', sound: true, reacts: false, x: 3 }))
      .toEqual({ enabled: true, palette: 'lilac', accessory: 'cap', size: 'large', sound: true, reacts: false, followCursor: false, x: 1, y: DEFAULT_COMPANION.y })
    expect(sanitizeCompanion({ palette: 'neon', accessory: 'crown', size: 'huge', x: Number.NaN })).toEqual(DEFAULT_COMPANION)
    expect(sanitizeCompanion({ followCursor: true }).followCursor).toBe(true)
    expect(sanitizeCompanion({ followCursor: 'yes' }).followCursor).toBe(false)
  })

  it('keeps the cursor follower close without covering the pointer, including near window edges', () => {
    expect(companionCursorPosition({ x: 400, y: 300 }, { width: 800, height: 600 }, 64)).toEqual({ left: 416, top: 316 })
    for (const cursor of [{ x: 4, y: 5 }, { x: 798, y: 598 }]) {
      const pet = companionCursorPosition(cursor, { width: 800, height: 600 }, 64)
      expect(cursor.x < pet.left || cursor.x > pet.left + 64).toBe(true)
      expect(cursor.y < pet.top || cursor.y > pet.top + 64).toBe(true)
      expect(pet.left).toBeGreaterThanOrEqual(8)
      expect(pet.top).toBeGreaterThanOrEqual(8)
    }
  })

  it('sanitizes vertical positions and defaults old settings safely', () => {
    expect(sanitizeCompanion({ x: 0.25 })).toMatchObject({ x: 0.25, y: DEFAULT_COMPANION.y })
    expect(sanitizeCompanion({ x: -1, y: 2 })).toMatchObject({ x: 0, y: 1 })
    expect(sanitizeCompanion({ y: Number.NaN }).y).toBe(DEFAULT_COMPANION.y)
  })

  it('positions the companion inside the viewport and persists normalized coordinates', () => {
    expect(positionCompanion({ x: 1, y: 1 }, { width: 800, height: 600 }, 64)).toEqual({ left: 728, top: 528 })
    expect(positionCompanion({ x: -1, y: 2 }, { width: 200, height: 100 }, 88)).toEqual({ left: 8, top: 8 })
    expect(normalizeCompanionPoint({ left: 728, top: 528 }, { width: 800, height: 600 }, 64)).toEqual({ x: 1, y: 1 })
  })

  it('waits before it works, works before it rests, and sleeps after a quiet while', () => {
    const now = 10 * SLEEP_AFTER_MS
    expect(moodFor([{ id: 'a', busy: true, needsYou: false }, { id: 'b', busy: false, needsYou: true }], now, now)).toBe('waiting')
    expect(moodFor([{ id: 'a', busy: true, needsYou: false }], now, now)).toBe('working')
    expect(moodFor([{ id: 'a', busy: false, needsYou: false }], now - 1000, now)).toBe('idle')
    expect(moodFor([], now - SLEEP_AFTER_MS, now)).toBe('sleeping')
  })
})

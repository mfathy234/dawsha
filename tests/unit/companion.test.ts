import { describe, expect, it } from 'vitest'
import { DEFAULT_COMPANION, companionOnByDefault, moodFor, normalizeCompanionPoint, positionCompanion, sanitizeCompanion, SLEEP_AFTER_MS } from '../../src/shared/companion'

describe('companion', () => {
  it('is on by default, forgets the old cursor follower and keeps only known choices', () => {
    expect(sanitizeCompanion(undefined)).toEqual(DEFAULT_COMPANION)
    expect(DEFAULT_COMPANION).toMatchObject({ enabled: true, introSeen: false, defaultedOn: true })
    expect(sanitizeCompanion({ enabled: true, palette: 'lilac', accessory: 'cap', size: 'large', sound: true, reacts: false, x: 3 }))
      .toEqual({ ...DEFAULT_COMPANION, enabled: true, palette: 'lilac', accessory: 'cap', size: 'large', sound: true, reacts: false, x: 1 })
    expect(sanitizeCompanion({ palette: 'neon', accessory: 'crown', size: 'huge', x: Number.NaN })).toEqual(DEFAULT_COMPANION)
    expect(sanitizeCompanion({ followCursor: true })).toEqual(DEFAULT_COMPANION)
    expect(sanitizeCompanion({ followCursor: true })).not.toHaveProperty('followCursor')
    expect(sanitizeCompanion({ enabled: false }).enabled).toBe(false)
    expect(sanitizeCompanion({ introSeen: 'yes', defaultedOn: 1 })).toMatchObject({ introSeen: false, defaultedOn: true })
  })

  it('turns the companion on once for a profile that never changed it', () => {
    const saved = { palette: 'mint', accessory: 'none', size: 'medium', sound: false, reacts: true, followCursor: false, x: 0.92, y: 0.92 }
    const migrated = companionOnByDefault({ version: 2, companion: { ...saved, enabled: false } }) as { companion: Record<string, unknown> }
    expect(migrated.companion).toMatchObject({ enabled: true, defaultedOn: true })
    expect(sanitizeCompanion(migrated.companion)).toMatchObject({ enabled: true, defaultedOn: true, introSeen: false })
  })

  it('keeps an off the owner chose, and runs only once', () => {
    const customised = { enabled: false, palette: 'lilac', accessory: 'none', size: 'medium', sound: false, reacts: true, x: 0.92, y: 0.92 }
    const kept = companionOnByDefault({ companion: customised }) as { companion: Record<string, unknown> }
    expect(kept.companion).toMatchObject({ enabled: false, defaultedOn: true })
    const done = { companion: { ...DEFAULT_COMPANION, enabled: false } }
    expect(companionOnByDefault(done)).toBe(done)
    const moved = companionOnByDefault({ companion: { enabled: false, x: 0.3 } }) as { companion: Record<string, unknown> }
    expect(moved.companion.enabled).toBe(false)
  })

  it('keeps an off for someone who had set the old follow cursor option', () => {
    const kept = companionOnByDefault({ companion: { enabled: false, followCursor: true } }) as { companion: Record<string, unknown> }
    expect(kept.companion.enabled).toBe(false)
  })

  it('does not replay the introduction for someone who already had the companion on', () => {
    const migrated = companionOnByDefault({ companion: { enabled: true, palette: 'sky' } }) as { companion: Record<string, unknown> }
    expect(migrated.companion).toMatchObject({ enabled: true, introSeen: true, defaultedOn: true })
  })

  it('leaves files without a companion, and non-objects, alone', () => {
    expect(companionOnByDefault({ version: 2 })).toEqual({ version: 2 })
    expect(companionOnByDefault(null)).toBeNull()
    expect(companionOnByDefault('x')).toBe('x')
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

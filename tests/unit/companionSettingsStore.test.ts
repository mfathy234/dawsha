import { mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { SettingsStore } from '../../src/main/settingsStore'
import { defaultSettings } from '../../src/shared/settingsSchema'

const saved = (companion: Record<string, unknown>): string => {
  const file = join(mkdtempSync(join(tmpdir(), 'dawsha-pip-')), 'settings.json')
  writeFileSync(file, JSON.stringify({ lastSeenVersion: '1.16.2', companion }))
  return file
}

describe('companion on by default', () => {
  it('is on for a new profile', () => {
    expect(defaultSettings().companion).toMatchObject({ enabled: true, introSeen: false })
  })

  it('turns on once for a profile saved with the old off default, then leaves a later off alone', () => {
    const file = saved({ enabled: false, palette: 'mint', accessory: 'none', size: 'medium', sound: false, reacts: true, followCursor: false, x: 0.92, y: 0.92 })
    const store = new SettingsStore(file)
    expect(store.load().settings.companion).toMatchObject({ enabled: true, defaultedOn: true, introSeen: false })
    expect(store.get().companion).not.toHaveProperty('followCursor')
    store.update({ companion: { ...store.get().companion, enabled: false } })
    store.flushSync()
    expect(new SettingsStore(file).load().settings.companion.enabled).toBe(false)
  })

  it('keeps it off for a profile where the companion was customised and turned off', () => {
    const file = saved({ enabled: false, palette: 'lilac', accessory: 'cap' })
    expect(new SettingsStore(file).load().settings.companion).toMatchObject({ enabled: false, palette: 'lilac' })
  })
})

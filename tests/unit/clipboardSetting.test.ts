import { describe, expect, it } from 'vitest'
import { defaultSettings, migrateSettings } from '../../src/shared/settingsSchema'
import { INCLUDED_KEYS } from '../../src/shared/settingsTransfer'

describe('clipboard without a question', () => {
  it('has no ask-before-clipboard setting, and an old saved true is dropped', () => {
    expect('askBeforeClipboard' in defaultSettings()).toBe(false)
    expect('askBeforeClipboard' in migrateSettings({ askBeforeClipboard: true })).toBe(false)
    expect(INCLUDED_KEYS).not.toContain('askBeforeClipboard')
  })
})

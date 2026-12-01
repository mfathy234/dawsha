import { describe, expect, it } from 'vitest'
import { defaultSettings, migrateSettings } from '../../src/shared/settingsSchema'
import { sectionsMatching } from '../../src/shared/settingsSearch'
import { INCLUDED_KEYS } from '../../src/shared/settingsTransfer'

describe('ask before clipboard setting', () => {
  it('defaults off and turns on only for true', () => {
    expect(defaultSettings().askBeforeClipboard).toBe(false)
    expect(migrateSettings({}).askBeforeClipboard).toBe(false)
    expect(migrateSettings({ askBeforeClipboard: 'yes' }).askBeforeClipboard).toBe(false)
    expect(migrateSettings({ askBeforeClipboard: true }).askBeforeClipboard).toBe(true)
  })

  it('travels with exported settings and is found by search', () => {
    expect(INCLUDED_KEYS).toContain('askBeforeClipboard')
    const sections = [{ id: 'general', label: 'General', lede: '' }]
    expect(sectionsMatching(sections, 'clipboard')).toEqual(sections)
  })
})

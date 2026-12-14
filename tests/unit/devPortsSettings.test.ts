import { describe, expect, it } from 'vitest'
import { applyPreset, hiddenWidgets, sanitizeHomeLayout, WIDGET_IDS } from '../../src/shared/homeLayout'
import { defaultSettings, migrateSettings } from '../../src/shared/settingsSchema'
import { buildTransferData } from '../../src/shared/settingsTransfer'

describe('dev ports settings and Home widget', () => {
  it('hides noise unless the owner turns it off, and travels with exported settings', () => {
    expect(defaultSettings().showAllPorts).toBe(false)
    expect(migrateSettings({}).showAllPorts).toBe(false)
    expect(migrateSettings({ showAllPorts: true }).showAllPorts).toBe(true)
    expect(migrateSettings({ showAllPorts: 'yes' }).showAllPorts).toBe(false)
    expect(buildTransferData({ ...defaultSettings(), showAllPorts: true }).showAllPorts).toBe(true)
  })

  it('keeps saved Home layouts valid: the widget is only in the gallery until it is added', () => {
    expect(WIDGET_IDS).toContain('ports')
    const saved = sanitizeHomeLayout({ widgets: [{ id: 'brief', w: 12, h: 2 }] })
    expect(saved.widgets.map(item => item.id)).toEqual(['brief'])
    expect(hiddenWidgets(applyPreset(saved, 'focus'))).toContain('ports')
    expect(sanitizeHomeLayout({ widgets: [{ id: 'ports', w: 4, h: 5 }] }).widgets).toEqual([{ id: 'ports', w: 4, h: 5 }])
  })
})

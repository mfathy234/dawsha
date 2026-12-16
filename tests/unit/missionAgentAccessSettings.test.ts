import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { SettingsStore } from '../../src/main/settingsStore'
import { defaultSettings, migrateSettings } from '../../src/shared/settingsSchema'
import { buildTransferData, EXCLUDED_KEYS } from '../../src/shared/settingsTransfer'

describe('Missions agent access setting', () => {
  it('is off unless saved as exactly true', () => {
    expect(defaultSettings().missionAgentAccess).toBe(false)
    expect(migrateSettings({}).missionAgentAccess).toBe(false)
    expect(migrateSettings({ missionAgentAccess: true }).missionAgentAccess).toBe(true)
    for (const value of ['true', 1, {}, null]) {
      expect(migrateSettings({ missionAgentAccess: value }).missionAgentAccess).toBe(false)
    }
  })

  it('persists enabling and revoking without touching HTTP settings', () => {
    const dir = mkdtempSync(join(tmpdir(), 'dawsha-mission-access-'))
    try {
      const file = join(dir, 'settings.json')
      const store = new SettingsStore(file)
      const http = store.load().settings.http
      for (const enabled of [true, false]) {
        store.update({ missionAgentAccess: enabled })
        store.flushSync()
        expect(JSON.parse(readFileSync(file, 'utf8')).missionAgentAccess).toBe(enabled)
        expect(new SettingsStore(file).load().settings.missionAgentAccess).toBe(enabled)
        expect(store.get().http).toEqual(http)
      }
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })

  it('stays on this computer', () => {
    expect(EXCLUDED_KEYS).toContain('missionAgentAccess')
    expect(buildTransferData({ ...defaultSettings(), missionAgentAccess: true })).not.toHaveProperty('missionAgentAccess')
  })
})

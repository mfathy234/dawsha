import { expect, it } from 'vitest'
import { mkdtemp, rm } from 'node:fs/promises'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { SettingsStore } from '../../src/main/settingsStore'
import { DEFAULT_HTTP_SETTINGS } from '../../src/shared/http/types'

it('notifies HTTP lifecycle when settings are changed through the general settings API', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'dawsha-http-settings-'))
  try {
    const store = new SettingsStore(join(dir, 'settings.json')); store.load()
    const observed: string[] = []
    const stop = store.onChange(settings => observed.push(settings.http.agentAccess))
    store.update({ http: { ...DEFAULT_HTTP_SETTINGS, agentAccess: 'off' } })
    stop(); store.update({ http: DEFAULT_HTTP_SETTINGS })
    expect(observed).toEqual(['off'])
  } finally { await rm(dir, { recursive: true, force: true }) }
})

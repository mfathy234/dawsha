import { existsSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { SettingsStore } from '../../src/main/settingsStore'

const create = () => {
  const directory = mkdtempSync(join(tmpdir(), 'dawsha-save-'))
  return { directory, file: join(directory, 'settings.json'), store: new SettingsStore(join(directory, 'settings.json')) }
}
const until = async (check: () => boolean): Promise<void> => {
  for (let tries = 0; tries < 100 && !check(); tries += 1) await new Promise((resolve) => setTimeout(resolve, 20))
}

describe('settings saving', () => {
  it('does not write on update, then writes once, compact', async () => {
    const { file, store } = create()
    store.update({ sidebarCollapsed: true })
    store.update({ showRecap: false })
    expect(existsSync(file)).toBe(false)
    await until(() => existsSync(file))
    const text = readFileSync(file, 'utf8')
    expect(text).not.toContain('\n')
    const saved = JSON.parse(text)
    expect(saved.sidebarCollapsed).toBe(true)
    expect(saved.showRecap).toBe(false)
  })

  it('flushSync writes pending changes at once and leaves no temp file', () => {
    const { directory, file, store } = create()
    store.update({ sidebarCollapsed: true })
    store.flushSync()
    expect(JSON.parse(readFileSync(file, 'utf8')).sidebarCollapsed).toBe(true)
    expect(readdirSync(directory).filter((name) => name.endsWith('.tmp'))).toEqual([])
  })

  it('a change made while a write is in flight is saved by a follow-up write', async () => {
    const { file, store } = create()
    store.update({ sidebarCollapsed: true })
    await until(() => existsSync(file))
    store.update({ sidebarCollapsed: false })
    await until(() => JSON.parse(readFileSync(file, 'utf8')).sidebarCollapsed === false)
    expect(JSON.parse(readFileSync(file, 'utf8')).sidebarCollapsed).toBe(false)
  })

  it('flushSync with nothing pending does not touch the file', () => {
    const { file, store } = create()
    writeFileSync(file, '{"marker":1}')
    store.flushSync()
    expect(readFileSync(file, 'utf8')).toBe('{"marker":1}')
  })
})

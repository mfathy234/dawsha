import { describe, expect, it, vi } from 'vitest'

const areas = ['lsp', 'debug', 'testing', 'localHistory', 'profiler', 'explorer', 'workbench'] as const

vi.mock('electron', () => ({ app: { getPath: vi.fn(() => '.'), on: vi.fn(), once: vi.fn() }, ipcMain: { handle: vi.fn(), on: vi.fn() }, ipcRenderer: { invoke: vi.fn(), on: vi.fn(), send: vi.fn(), removeListener: vi.fn() } }))

describe('area IPC registration', () => {
  it('lists every area in the shared channel index', async () => {
    const { AREA_IPC } = await import('../../src/shared/areaIpc')
    expect(Object.keys(AREA_IPC).sort()).toEqual([...areas].sort())
  })

  it('namespaces every channel by its area and keeps channel names unique', async () => {
    const { AREA_IPC } = await import('../../src/shared/areaIpc')
    const all: string[] = []
    for (const area of areas) {
      for (const channel of Object.values(AREA_IPC[area]) as string[]) {
        expect(channel.startsWith(`${area}:`)).toBe(true)
        all.push(channel)
      }
    }
    expect(new Set(all).size).toBe(all.length)
  })

  it('registers all main registrars through the one aggregator', async () => {
    const { AREA_REGISTRARS, registerAreaIpc } = await import('../../src/main/areaIpc')
    expect(AREA_REGISTRARS).toHaveLength(areas.length)
    expect(AREA_REGISTRARS.map(register => register.name).sort()).toEqual(areas.map(area => `register${area[0].toUpperCase()}${area.slice(1)}Ipc`).sort())
    expect(() => registerAreaIpc({ known: async () => null, window: () => null })).not.toThrow()
  })

  it('exposes one preload fragment per area', async () => {
    const { createAreaPreload } = await import('../../src/preload/areas')
    expect(Object.keys(createAreaPreload()).sort()).toEqual([...areas].sort())
  })
})

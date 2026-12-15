import { describe, expect, it, vi } from 'vitest'
import { ClipboardHistory } from '../../src/main/clipboardHistory'
import type { ClipEntry } from '../../src/shared/clipboardHistory'

function make(initial: ClipEntry[] | null = null, enabled = true) {
  let tick = 0
  let id = 0
  const saved: ClipEntry[][] = []
  const load = vi.fn(async () => initial)
  const writeText = vi.fn()
  const changed = vi.fn()
  const history = new ClipboardHistory({
    file: { load, save: (list) => void saved.push(list) },
    enabled: () => enabled,
    persisted: () => true,
    writeText,
    changed,
    now: () => (tick += 1),
    newId: () => `id${(id += 1)}`
  })
  return { history, load, saved, writeText, changed }
}

const all = { query: '', pinnedOnly: false, offset: 0, limit: 50 }

describe('ClipboardHistory', () => {
  it('does not read or decrypt the file until the panel asks for a page', async () => {
    const { history, load } = make([{ id: 'a', text: 'old', at: 1, pinned: false }])
    expect(load).not.toHaveBeenCalled()
    const page = await history.page(all)
    expect(load).toHaveBeenCalledTimes(1)
    expect(page.items.map((item) => item.preview)).toEqual(['old'])
  })

  it('holds copies made before the first load and merges them with the saved list', async () => {
    const { history, saved } = make([{ id: 'a', text: 'old', at: 1, pinned: true }])
    history.record('npm run dev')
    history.record('SELECT 1 FROM t')
    const page = await history.page(all)
    expect(page.items.map((item) => item.preview)).toEqual(['SELECT 1 FROM t', 'npm run dev', 'old'])
    expect(saved).toHaveLength(1)
    expect(page.pinned).toBe(1)
    expect(page.all).toBe(3)
  })

  it('records nothing while the setting is off, and skips secrets', async () => {
    const off = make(null, false)
    off.history.record('hello')
    expect((await off.history.page(all)).total).toBe(0)
    const on = make()
    await on.history.page(all)
    on.history.record('ghp_abcdefghijklmnopqrstuvwxyz0123456789')
    on.history.record('fine text')
    expect((await on.history.page(all)).items.map((item) => item.preview)).toEqual(['fine text'])
  })

  it('searches, pages and cuts previews, keeping the full text in main', async () => {
    const { history } = make()
    await history.page(all)
    history.record('x'.repeat(2000))
    history.record('find me')
    history.record('other')
    const found = await history.page({ ...all, query: 'find' })
    expect(found.items).toHaveLength(1)
    const big = (await history.page({ ...all, query: 'xxx' })).items[0]
    expect(big.truncated).toBe(true)
    expect(big.preview.length).toBeLessThan(700)
    expect(big.length).toBe(2000)
    expect(await history.text(big.id)).toHaveLength(2000)
    expect((await history.page({ ...all, limit: 2 })).items).toHaveLength(2)
  })

  it('pins, removes one, clears the unpinned and copies back to the system clipboard', async () => {
    const { history, writeText } = make()
    await history.page(all)
    history.record('one')
    history.record('two')
    history.record('three')
    const ids = (await history.page(all)).items.map((item) => item.id)
    await history.togglePin(ids[2])
    await history.remove(ids[0])
    expect((await history.page(all)).items.map((item) => item.preview)).toEqual(['two', 'one'])
    expect(await history.clearUnpinned()).toBe(1)
    expect((await history.page({ ...all, pinnedOnly: true })).items.map((item) => item.preview)).toEqual(['one'])
    expect(await history.copy(ids[2])).toBe(true)
    expect(writeText).toHaveBeenCalledWith('one')
    expect(await history.copy('missing')).toBe(false)
  })
})

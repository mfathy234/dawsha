import { afterEach, describe, expect, it, vi } from 'vitest'

vi.mock('../../src/renderer/api', () => ({ api: {} }))
vi.mock('../../src/renderer/components/contextMenu', () => ({ openContextMenu: vi.fn() }))
vi.mock('../../src/renderer/components/dialogs', () => ({ promptDialog: vi.fn() }))

const { EditorBridge } = await import('../../src/renderer/files/debug/editorBridge')
const { debugStore } = await import('../../src/renderer/files/debug/store')

type GutterListener = (line: number, kind: string | null, event: MouseEvent) => void

function fakeEditor(lines = ['a', 'b', 'c']) {
  const gutter = new Set<GutterListener>()
  let dirty: () => void = () => undefined
  const off = vi.fn()
  const editor = {
    onGutterClick: (cb: GutterListener) => { gutter.add(cb); return () => { off(); gutter.delete(cb) } },
    onDirty: (cb: () => void) => { dirty = cb },
    setDecorations: vi.fn(), lineCount: () => lines.length, lineText: (line: number) => lines[line - 1] ?? '', revealLine: vi.fn()
  }
  return { editor: editor as never, click: (line: number, kind: string | null) => gutter.forEach((cb) => cb(line, kind, { shiftKey: false } as MouseEvent)), edit: () => dirty(), off, gutter }
}

vi.stubGlobal('window', globalThis)

afterEach(() => {
  vi.useRealTimers()
  debugStore.breakpoints = {}
})

describe('editor bridge', () => {
  const bridge = () => new EditorBridge({ relative: (path) => path, runEntry: () => undefined })

  it('toggles a breakpoint from a breakpoint click and ignores a click on a test glyph', () => {
    const target = bridge()
    const fake = fakeEditor()
    target.attach({ path: 'a.ts', editor: fake.editor, status: 'ready' })
    fake.click(2, 'test-run')
    fake.click(2, 'test-fail')
    expect(debugStore.breakpoints['a.ts'] ?? []).toHaveLength(0)
    fake.click(2, null)
    expect(debugStore.breakpoints['a.ts']).toHaveLength(1)
    fake.click(2, 'breakpoint')
    expect(debugStore.breakpoints['a.ts'] ?? []).toHaveLength(0)
  })

  it('lets go of a closed editor: its click listener, its pending follow timer and its entry', () => {
    vi.useFakeTimers()
    const target = bridge()
    const fake = fakeEditor()
    const doc = { path: 'a.ts', editor: fake.editor, status: 'ready' }
    debugStore.breakpoints = { 'a.ts': [{ line: 2, enabled: true } as never] }
    target.attach(doc)
    fake.edit()
    expect(vi.getTimerCount()).toBe(1)
    target.detach(doc)
    expect(fake.off).toHaveBeenCalledTimes(1)
    expect(fake.gutter.size).toBe(0)
    expect(vi.getTimerCount()).toBe(0)
    fake.edit()
    expect(vi.getTimerCount()).toBe(0)
    expect(target.supported).toBe(false)
  })
})

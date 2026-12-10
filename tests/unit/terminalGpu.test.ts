import { expect, it, vi } from 'vitest'
import { WEBGL_RETRY_MS, recoverFromContextLoss, releaseRenderer, reserveRenderer, type LostRenderer } from '../../src/renderer/terminalGpu'

const lost = (visible: boolean, calls: string[]): LostRenderer => ({
  dispose: () => calls.push('dispose'),
  release: () => calls.push('release'),
  guard: () => calls.push('guard'),
  visible: () => visible,
  reload: () => calls.push('reload'),
})

it('guards the DOM renderer that replaces a lost WebGL context, so hidden panes stop measuring', () => {
  const calls: string[] = []
  recoverFromContextLoss(lost(false, calls), () => undefined)
  expect(calls).toEqual(['dispose', 'release', 'guard'])
})

it('puts WebGL back on a pane that is still on screen after a short wait', () => {
  const calls: string[] = []
  const later: Array<[() => void, number]> = []
  recoverFromContextLoss(lost(true, calls), (run, ms) => later.push([run, ms]))
  expect(calls).not.toContain('reload')
  expect(later).toHaveLength(1)
  expect(later[0][1]).toBe(WEBGL_RETRY_MS)
  later[0][0]()
  expect(calls.at(-1)).toBe('reload')
})

it('leaves a hidden pane on the guarded DOM renderer until it is shown again', () => {
  const calls: string[] = []
  recoverFromContextLoss(lost(false, calls), (run) => run())
  expect(calls).not.toContain('reload')
})

it('evicts a hidden renderer before allocating a thirteenth context', () => {
  const release = vi.fn()
  for (let i = 0; i < 12; i++) expect(reserveRenderer(String(i), { visible: () => i !== 3, release: i === 3 ? release : vi.fn() })).toBe(true)
  expect(reserveRenderer('visible', { visible: () => true, release: vi.fn() })).toBe(true)
  expect(release).toHaveBeenCalledOnce()
  expect(reserveRenderer('extra', { visible: () => true, release: vi.fn() })).toBe(false)
  for (let i = 0; i < 12; i++) releaseRenderer(String(i))
  releaseRenderer('visible')
})

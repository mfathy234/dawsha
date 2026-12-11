import { afterEach, expect, it, vi } from 'vitest'
import { DeliveryFeed } from '../../src/renderer/devops/deliveryFeed'
import { devops } from '../../src/renderer/devops/client'
import { deliverySnapshotTtl } from '../../src/shared/devops'

vi.mock('../../src/renderer/actions', () => ({ openSettings: vi.fn() }))
vi.mock('../../src/renderer/devops/client', () => ({
  devops: vi.fn(),
  unwrap: async (request: Promise<{ value: unknown }>) => (await request).value
}))

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

it('polls only while Brief is active and debounces reopening', async () => {
  vi.useFakeTimers()
  vi.stubGlobal('window', { clearInterval, setInterval })
  const snapshot = vi.fn(async () => ({ ok: true, value: { accounts: [], projects: [] } }))
  vi.mocked(devops).mockReturnValue({ snapshot } as ReturnType<typeof devops>)
  const feed = new DeliveryFeed(() => {})
  feed.update(true, 1, 'project', true)
  await vi.advanceTimersByTimeAsync(0)
  expect(snapshot.mock.calls).toEqual([['open']])
  feed.update(false, 1, 'project', true)
  await vi.advanceTimersByTimeAsync(29_000)
  feed.update(true, 1, 'project', true)
  expect(snapshot).toHaveBeenCalledTimes(1)
  await vi.advanceTimersByTimeAsync(60_000)
  expect(snapshot).toHaveBeenLastCalledWith(false)
  feed.update(false, 1, 'project', true)
  await vi.advanceTimersByTimeAsync(60_000)
  expect(snapshot).toHaveBeenCalledTimes(2)
  feed.update(true, 1, 'project', false)
  await vi.advanceTimersByTimeAsync(120_000)
  expect(snapshot.mock.calls).toEqual([['open'], [false], ['open']])
})

it('expires cached snapshots before the next scheduled refresh', () => {
  expect(deliverySnapshotTtl('open', 1)).toBe(30_000)
  expect(deliverySnapshotTtl(false, 1)).toBe(55_000)
  expect(deliverySnapshotTtl(false, 5)).toBe(295_000)
})

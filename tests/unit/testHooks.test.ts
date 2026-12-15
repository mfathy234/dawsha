import { afterEach, describe, expect, it, vi } from 'vitest'

afterEach(() => { vi.resetModules(); vi.doUnmock('electron'); delete process.env.DAWSHA_TEST_STUB })

describe('environment hooks for tests', () => {
  it('are read in development and in tests', async () => {
    process.env.DAWSHA_TEST_STUB = '/stub'
    vi.doMock('electron', () => ({ app: { isPackaged: false } }))
    const { testHook } = await import('../../src/main/testHooks')
    expect(testHook('DAWSHA_TEST_STUB')).toBe('/stub')
  })

  it('are ignored by a packaged app', async () => {
    process.env.DAWSHA_TEST_STUB = '/stub'
    vi.doMock('electron', () => ({ app: { isPackaged: true } }))
    const { testHook } = await import('../../src/main/testHooks')
    expect(testHook('DAWSHA_TEST_STUB')).toBeUndefined()
  })
})

import { afterEach, describe, expect, it } from 'vitest'
import { MockServers } from '../../src/main/http/mocks'
import { newRoute } from '../../src/shared/http/mockRoutes'
import type { Collection, MockHit, MockServer } from '../../src/shared/http/types'

const collection = (): Collection => ({
  id: 'c', name: 'C', dir: '', auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, variables: [], order: ['r1'], folders: {},
  requests: { r1: newRoute({ request: 'r1', example: 'e1' }, 'GET', '/api/ping') }
})
const mock = (): MockServer => ({ id: 'm', name: 'M', collectionId: 'c', port: 0, delayMs: 0, running: false })

let servers: MockServers | null = null
afterEach(async () => { await servers?.close(); servers = null })

describe('mock server log', () => {
  it('keeps the newest 200 calls in memory, newest first, and forgets them on request', async () => {
    const hits: MockHit[] = []
    servers = new MockServers(async () => collection(), (_id, hit) => hits.push(hit))
    const started = await servers.start(mock(), null)
    for (let i = 0; i < 205; i++) await (await fetch(`http://127.0.0.1:${started.port}/api/ping?n=${i}`)).text()
    await fetch(`http://127.0.0.1:${started.port}/missing`).then((response) => response.text())
    expect(hits).toHaveLength(206)
    const log = servers.log('m')
    expect(log).toHaveLength(200)
    expect(log[0]).toMatchObject({ path: '/missing', status: 404, exampleName: null })
    expect(log[1]).toMatchObject({ path: '/api/ping', status: 200 })
    servers.forget('m')
    expect(servers.log('m')).toEqual([])
  })

  it('binds the loopback address only and closes when stopped', async () => {
    servers = new MockServers(async () => collection(), () => undefined)
    const started = await servers.start(mock(), null)
    expect(servers.isRunning('m')).toBe(true)
    await servers.stop('m')
    expect(servers.isRunning('m')).toBe(false)
    await expect(fetch(`http://127.0.0.1:${started.port}/api/ping`)).rejects.toThrow()
  })
})

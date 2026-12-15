import { PassThrough } from 'node:stream'
import { describe, expect, it } from 'vitest'
import { DapClient, type Transport } from '../../src/main/debug/dap/client'
import { encodeMessage, FrameParser } from '../../src/main/debug/dap/framing'
import { isInside, toAbsolutePath, toRepoPath } from '../../src/main/debug/dap/paths'
import { capValue } from '../../src/main/debug/dap/values'

function loopback() {
  const toClient = new PassThrough()
  const sent: any[] = []
  const closers: Array<(error?: Error) => void> = []
  const parser = new FrameParser((message) => sent.push(message), () => {})
  const transport: Transport = {
    send: (data) => parser.push(data),
    onData: (listener) => { toClient.on('data', listener) },
    onClose: (listener) => { closers.push(listener) },
    close: () => { for (const listener of closers) listener() }
  }
  const reply = (message: unknown): void => { toClient.write(encodeMessage(message)) }
  return { transport, sent, reply }
}

describe('framing', () => {
  it('round-trips messages split at any byte, including multi-byte text', () => {
    const got: unknown[] = []
    const parser = new FrameParser((message) => got.push(message), () => {})
    const bytes = Buffer.concat([encodeMessage({ a: 'é漢' }), encodeMessage({ b: 2 })])
    for (let i = 0; i < bytes.length; i += 3) parser.push(bytes.subarray(i, i + 3))
    expect(got).toEqual([{ a: 'é漢' }, { b: 2 }])
  })

  it('reports a malformed header and a body that is not JSON', () => {
    const errors: string[] = []
    new FrameParser(() => {}, (error) => errors.push(error.message)).push(Buffer.from('Nope: 1\r\n\r\n'))
    new FrameParser(() => {}, (error) => errors.push(error.message)).push(Buffer.from('Content-Length: 3\r\n\r\nabc'))
    expect(errors).toHaveLength(2)
  })
})

describe('DapClient', () => {
  it('matches responses to requests and rejects failures with the adapter message', async () => {
    const { transport, sent, reply } = loopback()
    const client = new DapClient(transport)
    const ok = client.request('threads')
    const bad = client.request('evaluate', { expression: 'x' })
    expect(sent.map((m) => m.command)).toEqual(['threads', 'evaluate'])
    reply({ type: 'response', request_seq: sent[1].seq, success: false, message: 'nope' })
    reply({ type: 'response', request_seq: sent[0].seq, success: true, body: { threads: [] } })
    await expect(bad).rejects.toThrow('nope')
    await expect(ok).resolves.toEqual({ threads: [] })
  })

  it('times a request out and fails the pending ones when the adapter goes away', async () => {
    const { transport } = loopback()
    const client = new DapClient(transport, 20)
    await expect(client.request('threads')).rejects.toThrow('did not answer threads')
    const waiting = client.request('next', undefined, 5000)
    client.close()
    await expect(waiting).rejects.toThrow()
    await expect(client.request('next')).rejects.toThrow('not running')
  })

  it('delivers events and answers reverse requests, refusing unknown ones', async () => {
    const { transport, sent, reply } = loopback()
    const client = new DapClient(transport)
    const events: string[] = []
    client.onEvent((event) => events.push(event.event))
    client.onReverse('startDebugging', () => ({ ok: 1 }))
    reply({ type: 'event', event: 'stopped', body: {} })
    reply({ type: 'request', seq: 7, command: 'startDebugging', arguments: {} })
    reply({ type: 'request', seq: 8, command: 'runInTerminal', arguments: {} })
    await new Promise((resolve) => setTimeout(resolve, 20))
    expect(events).toEqual(['stopped'])
    expect(sent.find((m) => m.request_seq === 7)).toMatchObject({ success: true })
    expect(sent.find((m) => m.request_seq === 8)).toMatchObject({ success: false })
  })
})

describe('path mapping', () => {
  it('maps absolute paths to repo-relative ones with forward slashes, across drive-letter case', () => {
    expect(toRepoPath('D:\\proj\\shop', 'd:\\PROJ\\shop\\src\\Program.cs')).toBe('src/Program.cs')
    expect(toRepoPath('/work/shop/', '/work/shop/src/a.ts')).toBe('src/a.ts')
    expect(toRepoPath('/work/shop', '/work/shop-two/a.ts')).toBe('/work/shop-two/a.ts')
    expect(isInside('/work/shop', '/elsewhere/a.ts')).toBe(false)
  })

  it('maps repo paths back in the checkout own style', () => {
    expect(toAbsolutePath('D:\\proj\\shop', 'src/Program.cs')).toBe('D:\\proj\\shop\\src\\Program.cs')
    expect(toAbsolutePath('/work/shop', 'src/a.ts')).toBe('/work/shop/src/a.ts')
    expect(toAbsolutePath('/work/shop', '/other/a.ts')).toBe('/other/a.ts')
  })
})

describe('capValue', () => {
  it('cuts at 4 KB without splitting a character and flags it', () => {
    expect(capValue('short')).toEqual({ value: 'short' })
    const cut = capValue('é'.repeat(3000))
    expect(cut.truncated).toBe(true)
    expect(Buffer.byteLength(cut.value)).toBeLessThanOrEqual(4096)
    expect(cut.value).not.toContain('\uFFFD')
  })
})

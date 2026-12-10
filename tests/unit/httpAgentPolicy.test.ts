import { afterEach, describe, expect, it, vi } from 'vitest'
import { approvalPolicy } from '../../src/shared/http/policy'
import { HttpApprovalManager } from '../../src/main/http/approval'
import { DEFAULT_HTTP_SETTINGS, type HttpSettings, type SendRequest } from '../../src/shared/http/types'
import { defaultSettings, migrateSettings } from '../../src/shared/settingsSchema'

const settings = (agentAccess: HttpSettings['agentAccess'], trustedWriteEnvironments: string[] = []): HttpSettings => ({ ...DEFAULT_HTTP_SETTINGS, agentAccess, trustedWriteEnvironments })
const request = { caller: { kind: 'agent', paneId: 'pane', agent: 'codex', title: 'Codex' }, environmentId: 'env', request: { method: 'POST', url: 'https://example.test?token=private', name: 'Write', body: { type: 'raw', text: 'private' } } } as SendRequest

describe('HTTP agent approval policy', () => {
  afterEach(() => vi.useRealTimers())
  it.each(['GET', 'HEAD', 'OPTIONS'])('allows %s under ask-writes', method => expect(approvalPolicy(settings('ask-writes'), method, null)).toBe('allow'))
  it.each(['POST', 'PUT', 'PATCH', 'DELETE'])('asks for %s under ask-writes', method => expect(approvalPolicy(settings('ask-writes'), method, null)).toBe('ask'))
  it('denies off, asks all, and only trusts write environments under ask-writes', () => {
    expect(approvalPolicy(settings('off', ['env']), 'GET', 'env')).toBe('deny')
    expect(approvalPolicy(settings('ask-all', ['env']), 'GET', 'env')).toBe('ask')
    expect(approvalPolicy(settings('ask-all', ['env']), 'POST', 'env')).toBe('ask')
    expect(approvalPolicy(settings('ask-writes', ['env']), 'POST', 'env')).toBe('allow')
    expect(approvalPolicy(settings('never-ask'), 'POST', null)).toBe('allow')
  })
  it('emits masked approvals and remembers always-env after the person allows', async () => {
    let current = settings('ask-writes')
    const manager = new HttpApprovalManager({ settings: () => current, saveSettings: async next => { current = next }, mask: text => text.replaceAll('private', '***') })
    const changed: number[] = []
    manager.onChange(items => changed.push(items.length))
    const answer = manager.authorize(request, 'Development', 'Write')
    expect(JSON.stringify(manager.list())).not.toContain('private')
    await manager.answer(manager.list()[0].id, 'always-env')
    expect(await answer).toBe(true)
    expect(current.trustedWriteEnvironments).toEqual(['env'])
    expect(changed).toEqual([1, 0])
  })
  it('denies after the shared 120-second timeout and ignores late answers', async () => {
    vi.useFakeTimers()
    const manager = new HttpApprovalManager({ settings: () => settings('ask-writes'), saveSettings: async () => undefined, mask: text => text })
    const answer = manager.authorize(request)
    const id = manager.list()[0].id
    await vi.advanceTimersByTimeAsync(120_000)
    expect(await answer).toBe(false)
    expect(manager.list()).toEqual([])
    await manager.answer(id, 'allow')
    expect(manager.list()).toEqual([])
  })
  it('fails closed if remembering trust fails', async () => {
    const manager = new HttpApprovalManager({ settings: () => settings('ask-writes'), saveSettings: async () => { throw new Error('disk') }, mask: text => text })
    const pending = manager.authorize(request)
    await expect(manager.answer(manager.list()[0].id, 'always-env')).rejects.toThrow('disk')
    expect(await pending).toBe(false)
  })
  it('adds independent defaults and sanitizes persisted HTTP settings', () => {
    const first = defaultSettings()
    expect(first.http).toEqual(DEFAULT_HTTP_SETTINGS)
    first.http.trustedWriteEnvironments.push('different')
    expect(defaultSettings().http.trustedWriteEnvironments).toEqual([])
    expect(migrateSettings({ http: { agentAccess: 'invalid', historyLimit: -1, bodyCapBytes: Infinity, trustedWriteEnvironments: ['env', 'env', 7] } }).http)
      .toEqual({ ...DEFAULT_HTTP_SETTINGS, historyLimit: 1, trustedWriteEnvironments: ['env'] })
  })
})

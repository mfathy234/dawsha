import { describe, expect, it } from 'vitest'
import { hasErrors, parseDraft, validateDraft, type McpDraft } from '../../src/shared/mcpDraft'
import { restoreSecrets } from '../../src/shared/mcpEntry'
import type { McpServerFull } from '../../src/shared/mcp'

const draft = (over: Partial<McpDraft> = {}): McpDraft => ({ name: 'docs', agents: ['claude'], scope: 'user', projectId: null, transport: 'stdio', command: 'npx', args: ['-y', 'pkg'], env: [], url: '', headers: [], ...over })

describe('validateDraft', () => {
  it('accepts a complete command server', () => {
    expect(hasErrors(validateDraft(draft()))).toBe(false)
  })
  it('requires a name, a command and an agent', () => {
    const errors = validateDraft(draft({ name: ' ', command: '', agents: [] }))
    expect(errors.name).toBeTruthy()
    expect(errors.command).toBe('Enter the program to run, for example npx or uvx.')
    expect(errors.agents).toBeTruthy()
  })
  it('checks URLs for http and sse', () => {
    expect(validateDraft(draft({ transport: 'http', url: 'billing.internal/mcp' })).url).toBeTruthy()
    expect(validateDraft(draft({ transport: 'http', url: 'ftp://x.test' })).url).toBeTruthy()
    expect(hasErrors(validateDraft(draft({ transport: 'sse', url: 'https://x.test/sse' })))).toBe(false)
  })
  it('checks variable and header names and repeated keys', () => {
    const errors = validateDraft(draft({ env: [{ key: 'PLAN TOKEN', value: 'x' }, { key: 'A', value: '1' }, { key: 'a', value: '2' }] }))
    expect(errors.env0).toBeTruthy()
    expect(errors.env2).toBeTruthy()
    expect(validateDraft(draft({ transport: 'http', url: 'https://a.test', headers: [{ key: 'Bad Name', value: 'x' }] })).hdr0).toBeTruthy()
  })
  it('limits Codex names and rules out SSE and project scopes for it', () => {
    expect(validateDraft(draft({ agents: ['codex'], name: 'My docs' })).name).toBeTruthy()
    expect(validateDraft(draft({ agents: ['codex'], transport: 'sse', url: 'https://a.test' })).transport).toBeTruthy()
    expect(validateDraft(draft({ agents: ['claude', 'codex'], scope: 'project', projectId: 'p' })).scope).toBeTruthy()
    expect(validateDraft(draft({ scope: 'project', projectId: null })).scope).toBeTruthy()
  })
  it('refuses names that could poison an object', () => {
    expect(validateDraft(draft({ name: '__proto__' })).name).toBeTruthy()
  })
})

describe('parseDraft', () => {
  it('accepts a well-formed draft and drops unknown fields', () => {
    expect(parseDraft({ ...draft(), extra: 1 })).toEqual(draft())
  })
  it('refuses wrong types and over-long fields', () => {
    expect(parseDraft(null)).toBeNull()
    expect(parseDraft({ ...draft(), name: 'x'.repeat(65) })).toBeNull()
    expect(parseDraft({ ...draft(), transport: 'ws' })).toBeNull()
    expect(parseDraft({ ...draft(), agents: ['claude', 'bash'] })).toBeNull()
    expect(parseDraft({ ...draft(), env: [{ key: 1, value: 'x' }] })).toBeNull()
    expect(parseDraft({ ...draft(), args: new Array(101).fill('a') })).toBeNull()
  })
})

describe('restoreSecrets', () => {
  const server = {
    transport: { kind: 'stdio', command: 'x', args: ['--token=abcdefgh12345678', 'run'] },
    entries: [{ key: 'TOKEN', group: 'env', value: 'real-secret-value' }]
  } as unknown as McpServerFull
  it('puts kept env values and masked arguments back', () => {
    const restored = restoreSecrets(draft({ args: ['--token=••••••••', 'run'], env: [{ key: 'TOKEN', value: '••••••••', keep: true }] }), server)
    expect(restored?.env).toEqual([{ key: 'TOKEN', value: 'real-secret-value' }])
    expect(restored?.args).toEqual(['--token=abcdefgh12345678', 'run'])
  })
  it('fails when a kept value is gone', () => {
    expect(restoreSecrets(draft({ env: [{ key: 'OTHER', value: '', keep: true }] }), server)).toBeNull()
  })
})

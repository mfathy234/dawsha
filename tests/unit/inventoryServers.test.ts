import { describe, expect, it } from 'vitest'
import { parseInventory } from '../../src/shared/inventoryParse'

// The attachment shape is copied from real Claude Code logs (deferred_tools_delta), cut down to the fields the parser reads.
const lines = (...records: unknown[]): string => records.map((r) => JSON.stringify(r)).join('\n') + '\n'
const T = (second: number): string => new Date(Date.UTC(2026, 10, 30, 9, 0, second)).toISOString()
const MS = (second: number): number => Date.parse(T(second))

const delta = (second: number, extra: object) => ({
  type: 'attachment',
  timestamp: T(second),
  attachment: { type: 'deferred_tools_delta', addedNames: [], pendingMcpServers: [], needsAuthMcpServers: [], failedMcpServers: [], ...extra }
})
const use = (second: number, id: string, name: string) => ({ type: 'assistant', timestamp: T(second), message: { content: [{ type: 'tool_use', id, name, input: {} }] } })
const result = (second: number, id: string, isError = false) => ({
  type: 'user',
  timestamp: T(second),
  message: { content: [{ type: 'tool_result', tool_use_id: id, content: 'ok', ...(isError ? { is_error: true } : {}) }] }
})
const plan = { name: 'plan', errorCode: 'CONNECT_TIMEOUT', error: 'Version negotiation probe timed out after 5000ms' }

describe('servers that failed to connect', () => {
  it('lists a server Claude Code reports as failed, with its error', () => {
    const inventory = parseInventory('claude', lines(delta(1, { pendingMcpServers: ['plan'] }), delta(2, { failedMcpServers: [plan] })))
    expect(inventory.failedServers).toEqual([{ key: 'plan', name: 'Plan', server: 'plan', error: 'Version negotiation probe timed out after 5000ms', at: MS(2) }])
  })

  it('does not list a server that is only pending, or one a later record no longer reports', () => {
    expect(parseInventory('claude', lines(delta(1, { pendingMcpServers: ['plan'] }))).failedServers).toEqual([])
    expect(parseInventory('claude', lines(delta(1, { failedMcpServers: [plan] }), delta(2, { pendingMcpServers: ['plan'] }))).failedServers).toEqual([])
  })

  it('drops a failed server once one of its tools worked afterwards', () => {
    const worked = lines(delta(1, { failedMcpServers: [plan] }), use(2, 'p1', 'mcp__plan__get_plan'), result(3, 'p1'))
    expect(parseInventory('claude', worked).failedServers).toEqual([])
    const broken = lines(delta(1, { failedMcpServers: [plan] }), use(2, 'p1', 'mcp__plan__get_plan'), result(3, 'p1', true))
    expect(parseInventory('claude', broken).failedServers).toHaveLength(1)
  })

  it('ignores records without the list and records from helpers', () => {
    expect(parseInventory('claude', lines({ type: 'attachment', timestamp: T(1), attachment: { type: 'deferred_tools_delta', addedNames: [] } })).failedServers).toEqual([])
    expect(parseInventory('claude', lines({ ...delta(1, { failedMcpServers: [plan] }), isSidechain: true })).failedServers).toEqual([])
  })
})

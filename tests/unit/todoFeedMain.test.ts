import { describe, expect, it, vi } from 'vitest'
import { readTodoFeed, validTodoRequests } from '../../src/main/todoFeed'
import { EMPTY_INVENTORY, type InventoryResult } from '../../src/shared/chatInventory'
import { TODO_FEED_MAX, type TodoFeedRequest } from '../../src/shared/todoFeed'

vi.mock('../../src/main/transcriptExport', () => ({ locateSession: vi.fn(async () => null) }))

const request = (paneId: string): TodoFeedRequest => ({ paneId, agent: 'claude', sessionId: `s-${paneId}`, folder: 'C:\\work' })
const okResult = (steps: { text: string; status: 'pending' | 'in_progress' | 'completed' }[], modifiedAt: number): InventoryResult => ({
  status: 'ok', inventory: { ...EMPTY_INVENTORY, plan: { title: '', steps, updatedAt: 0 } }, version: 'v', truncated: false, modifiedAt
})

describe('validTodoRequests', () => {
  it('keeps well-formed requests and drops the rest', () => {
    const good = request('p1')
    const result = validTodoRequests([good, null, 'x', { ...good, agent: 'shell' }, { ...good, paneId: '' }, { ...good, sessionId: 3 }, { ...good, folder: undefined }])
    expect(result).toEqual([good])
  })

  it('refuses anything that is not a list and caps the list', () => {
    expect(validTodoRequests({})).toEqual([])
    expect(validTodoRequests(Array.from({ length: TODO_FEED_MAX + 10 }, (_, n) => request(`p${n}`)))).toHaveLength(TODO_FEED_MAX)
  })
})

describe('readTodoFeed', () => {
  it('reads each session in order and gives its progress with the log time', async () => {
    const order: string[] = []
    const read = vi.fn(async (raw: unknown): Promise<InventoryResult> => {
      const { sessionId } = raw as { sessionId: string }
      order.push(sessionId)
      return sessionId === 's-p1' ? okResult([{ text: 'A', status: 'in_progress' }], 777) : { status: 'no-session' }
    })
    const result = await readTodoFeed([request('p1'), request('p2')], read)
    expect(order).toEqual(['s-p1', 's-p2'])
    expect(result.get('p1')).toMatchObject({ done: 0, total: 1, logAt: 777 })
    expect(result.get('p2')).toBeNull()
  })

  it('reads as a background feed, without helpers, so a missing log is not searched for on every poll', async () => {
    const read = vi.fn(async (): Promise<InventoryResult> => ({ status: 'no-session' }))
    await readTodoFeed([request('p1')], read)
    expect(read).toHaveBeenCalledWith(expect.anything(), { helpers: false, background: true })
  })

  it('gives null for a log with no list', async () => {
    const result = await readTodoFeed([request('p1')], async () => okResult([], 5))
    expect(result.get('p1')).toBeNull()
  })
})

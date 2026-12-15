import { describe, expect, it } from 'vitest'
import { endUnixTree } from '../../src/main/runCommands/processes'

const gone = (): never => { throw Object.assign(new Error('no such process'), { code: 'ESRCH' }) }

describe('ending a process tree on Unix', () => {
  it('kills the group and returns once the group is gone', async () => {
    const calls: Array<[number, string | number]> = []
    let alive = true
    await endUnixTree(500, (pid, signal) => {
      calls.push([pid, signal])
      if (signal === 'SIGKILL') { alive = false; return true }
      if (alive) return true
      return gone()
    }, 200)
    expect(calls[0]).toEqual([-500, 'SIGKILL'])
  })

  it('falls back to the process itself when it leads no group', async () => {
    const calls: Array<[number, string | number]> = []
    let alive = true
    await endUnixTree(500, (pid, signal) => {
      calls.push([pid, signal])
      if (pid < 0) return gone()
      if (signal === 'SIGKILL') { alive = false; return true }
      return alive ? true : gone()
    }, 200)
    expect(calls).toContainEqual([500, 'SIGKILL'])
  })

  it('returns quietly when nothing is left to kill', async () => {
    await expect(endUnixTree(500, () => gone(), 100)).resolves.toBeUndefined()
  })

  it('reports a tree that survives the kill instead of claiming it stopped', async () => {
    await expect(endUnixTree(500, () => true, 80)).rejects.toThrow(/Could not stop/)
  })
})

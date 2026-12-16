import { EventEmitter } from 'node:events'
import { PassThrough } from 'node:stream'
import { expect, it, vi } from 'vitest'
import { callProvider, QuotaError } from '../../src/main/missions/provider'

const { launch } = vi.hoisted(() => ({launch:vi.fn()}))
vi.mock('node:child_process', async importOriginal => ({
  ...await importOriginal<typeof import('node:child_process')>(),spawn:launch
}))
vi.mock('../../src/main/executables', () => ({
  resolveExecutable:() => process.execPath, platformExecutableDirs:()=>[], claudeFallbackDirs:()=>[]
}))
function fixture() {
  const child = Object.assign(new EventEmitter(),{
    stdout:new PassThrough(),stderr:new PassThrough(),stdin:new PassThrough()
  })
  launch.mockReturnValueOnce(child)
  const controller = new AbortController()
  const reply = callProvider({provider:'claude',id:'agent'},'private goal',process.cwd(),controller.signal)
  return {child,controller,reply}
}
it('sends the prompt exclusively on stdin and returns only the final output',async () => {
  const {child,reply} = fixture()
  expect(child.stdin.read().toString()).toBe('private goal')
  expect(JSON.stringify(launch.mock.lastCall)).not.toContain('private goal')
  child.stdout.write('{"files":[]}')
  child.stderr.write('diagnostics')
  child.emit('close',0)
  expect(await reply).toBe('{"files":[]}')
})
it('identifies exhausted quota without recording raw logs', async () => {
  const {child,reply} = fixture()
  child.stderr.write('usage limit reached, private log')
  child.emit('close',1)
  await expect(reply).rejects.toBeInstanceOf(QuotaError)
  await expect(reply).rejects.not.toThrow('private log')
})
it('rejects oversized and cancelled replies',async () => {
  const first = fixture()
  first.child.stdout.write('x'.repeat(300001))
  first.child.emit('close',0)
  await expect(first.reply).rejects.toThrow('Stopped')
  const second = fixture()
  second.controller.abort()
  second.child.emit('close',0)
  await expect(second.reply).rejects.toThrow('Stopped')
})

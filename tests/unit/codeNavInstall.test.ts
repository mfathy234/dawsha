import { expect, it } from 'vitest'
import { CsharpTooling } from '../../src/main/codeNav/csharp'

it('only installs on request with a dotnet SDK, coalesces clicks and reports failures', async () => {
  const calls: string[][] = []
  const processes = {
    run: async (_command: string, args: string[]) => {
      calls.push(args)
      return args[0] === '--list-sdks' ? { ok: true, stdout: '10.0.100 [sdk]', error: '' } : { ok: false, stdout: '', error: 'feed unavailable' }
    }
  }
  const servers = new CsharpTooling(processes, (name: string) => name === 'dotnet' ? '/dotnet' : null)
  expect(await servers.canInstall()).toBe(true)
  expect(calls).toEqual([['--list-sdks']])
  const results = await Promise.all([servers.install(), servers.install()])
  expect(results).toEqual([{ ok: false, error: 'Could not install csharp-ls: feed unavailable' }, { ok: false, error: 'Could not install csharp-ls: feed unavailable' }])
  expect(calls).toEqual([['--list-sdks'], ['tool', 'install', '-g', 'csharp-ls', '--version', '0.20.0']])
})

it('does not offer an install for a runtime-only dotnet installation', async () => {
  const servers = new CsharpTooling({
    run: async () => ({ ok: true, stdout: '', error: '' })
  }, () => '/dotnet')
  expect(await servers.canInstall()).toBe(false)
  expect(await servers.install()).toMatchObject({ ok: false, error: expect.stringContaining('SDK') })
})

it('does not execute commands when dotnet is missing', async () => {
  const servers = new CsharpTooling({
    run: async () => { throw new Error('No dotnet executable exists.') }
  }, () => null)
  expect(await servers.canInstall()).toBe(false)
})

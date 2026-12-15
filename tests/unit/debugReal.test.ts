import { afterAll, describe, expect, it } from 'vitest'
import { enabled, freePort, harness, run, tempProject, write } from '../support/realDebugHarness'

const PROGRAM = (port: number): string => `var builder = WebApplication.CreateBuilder(args);
var app = builder.Build();
app.MapGet("/sum/{n:int}", (int n) =>
{
    var total = 0;
    for (var i = 1; i <= n; i++)
    {
        total += i;
    }
    var label = "sum";
    return Results.Text($"{label}={total}");
});
app.Run("http://127.0.0.1:${port}");
`

async function webProject(): Promise<{ root: string; port: number }> {
  const root = await tempProject('web')
  await run('dotnet', ['new', 'web', '-n', 'Shop.Api', '-o', 'src/Shop.Api', '--no-restore'], root)
  const port = await freePort()
  await write(root, 'src/Shop.Api/Program.cs', PROGRAM(port))
  await write(root, 'src/Shop.Api/Properties/launchSettings.json', JSON.stringify({ profiles: { http: { commandName: 'Project', applicationUrl: `http://127.0.0.1:${port}`, environmentVariables: { ASPNETCORE_ENVIRONMENT: 'Development' } } } }))
  await run('dotnet', ['restore', 'src/Shop.Api'], root)
  return { root, port }
}

const get = async (url: string): Promise<string> => (await fetch(url)).text()

describe.skipIf(!enabled)('real debuggers', () => {
  const h = harness()
  afterAll(() => h.dispose())

  it('debugs an ASP.NET Core minimal API with SharpDbg', async () => {
    await h.install('sharpdbg')
    const { root, port } = await webProject()
    const config = 'src/Shop.Api/Shop.Api.csproj#http'
    await h.sessions.setBreakpoints(null, root, 'src/Shop.Api/Program.cs', [{ line: 8, enabled: true }])
    const outcome = await h.runs.run(root, config, 'debug')
    expect(outcome).toMatchObject({ ok: true })
    if (!outcome.ok) return
    const app = outcome.app
    await expect.poll(() => h.outputOf(app), { timeout: 60_000, interval: 200 }).toContain('Now listening')
    const startPauses = h.pausedCount()
    const request = get(`http://127.0.0.1:${port}/sum/4`)
    const stop = await h.nextPause(startPauses)
    expect(stop.reason).toBe('breakpoint')
    expect(stop.top).toMatchObject({ file: 'src/Shop.Api/Program.cs', line: 8 })
    const stack = await h.sessions.stack(stop.id, 0)
    expect(stack.frames[0].file).toBe('src/Shop.Api/Program.cs')
    const scopes = await h.sessions.scopes(stop.id, stack.frames[0].id)
    const locals = await h.sessions.variables(stop.id, scopes[0].ref, 0)
    const names = locals.items.map((item) => item.name)
    expect(names).toEqual(expect.arrayContaining(['n', 'total', 'i']))
    expect(locals.items.find((item) => item.name === 'n')?.value).toBe('4')
    const before = h.pausedCount()
    await h.sessions.control(stop.id, 'stepOver')
    const stepped = await h.nextPause(before)
    expect(stepped.top?.line).toBeGreaterThan(8)
    await h.sessions.setBreakpoints(null, root, 'src/Shop.Api/Program.cs', [{ line: 8, enabled: true, condition: 'i == 3' }])
    const mark = h.pausedCount()
    await h.sessions.control(stop.id, 'continue')
    const conditional = await h.nextPause(mark)
    expect(conditional.top?.line).toBe(8)
    const frame = (await h.sessions.stack(conditional.id, 0)).frames[0]
    const evaluated = await h.sessions.evaluate(conditional.id, frame.id, 'i', 'watch')
    expect(evaluated.value).toBe('3')
    await h.sessions.setBreakpoints(null, root, 'src/Shop.Api/Program.cs', [])
    await h.sessions.control(conditional.id, 'continue')
    expect(await request).toBe('sum=10')
    await h.runs.stop(app.id)
    expect(h.runs.list().find((item) => item.id === app.id)?.status).toBe('exited')
    await expect.poll(() => get(`http://127.0.0.1:${port}/sum/1`).then(() => 'up', () => 'down'), { timeout: 15_000 }).toBe('down')
  }, 600_000)

  it('debugs the same project with the netcoredbg fallback', async () => {
    const fallback = harness('netcoredbg')
    try {
      await fallback.install('netcoredbg')
      expect(await fallback.toolchain.dotnetDebugger()).toBe('netcoredbg')
      const { root, port } = await webProject()
      await fallback.sessions.setBreakpoints(null, root, 'src/Shop.Api/Program.cs', [{ line: 8, enabled: true }])
      const outcome = await fallback.runs.run(root, 'src/Shop.Api/Shop.Api.csproj#http', 'debug')
      expect(outcome).toMatchObject({ ok: true })
      if (!outcome.ok) return
      await expect.poll(() => fallback.outputOf(outcome.app), { timeout: 60_000, interval: 200 }).toContain('Now listening')
      const request = get(`http://127.0.0.1:${port}/sum/2`)
      const stop = await fallback.nextPause(0)
      expect(stop.top).toMatchObject({ file: 'src/Shop.Api/Program.cs', line: 8 })
      const frame = (await fallback.sessions.stack(stop.id, 0)).frames[0]
      const scopes = await fallback.sessions.scopes(stop.id, frame.id)
      const locals = await fallback.sessions.variables(stop.id, scopes[0].ref, 0)
      expect(locals.items.find((item) => item.name === 'n')?.value).toBe('2')
      await fallback.sessions.setBreakpoints(null, root, 'src/Shop.Api/Program.cs', [])
      await fallback.sessions.control(stop.id, 'continue')
      expect(await request).toBe('sum=3')
      await fallback.runs.stop(outcome.app.id)
    } finally { await fallback.dispose() }
  }, 600_000)

  it('debugs a Node script with js-debug and its child sessions', async () => {
    await h.install('js-debug')
    const root = await tempProject('node')
    const port = await freePort()
    await write(root, 'package.json', JSON.stringify({ name: 'orders', scripts: { dev: 'node server.js' } }))
    await write(root, 'server.js', `const http = require('node:http')
http.createServer((req, res) => {
  const n = Number(req.url.split('/').pop())
  let total = 0
  for (let i = 1; i <= n; i++) {
    total += i
  }
  res.end('sum=' + total)
}).listen(${port}, '127.0.0.1', () => console.log('listening ${port}'))
`)
    await h.sessions.setBreakpoints(null, root, 'server.js', [{ line: 6, enabled: true }])
    const outcome = await h.runs.run(root, 'package.json#dev', 'debug')
    expect(outcome).toMatchObject({ ok: true })
    if (!outcome.ok) return
    await expect.poll(() => h.outputOf(outcome.app), { timeout: 60_000, interval: 200 }).toContain('listening')
    const startPauses = h.pausedCount()
    const request = get(`http://127.0.0.1:${port}/sum/4`)
    const stop = await h.nextPause(startPauses)
    expect(stop.reason).toBe('breakpoint')
    expect(stop.top).toMatchObject({ file: 'server.js', line: 6 })
    const frame = (await h.sessions.stack(stop.id, 0)).frames[0]
    const scopes = await h.sessions.scopes(stop.id, frame.id)
    const local = scopes.find((scope) => /local/i.test(scope.name)) ?? scopes[0]
    const locals = await h.sessions.variables(stop.id, local.ref, 0)
    expect(locals.items.find((item) => item.name === 'n')?.value).toBe('4')
    const before = h.pausedCount()
    await h.sessions.control(stop.id, 'stepOver')
    expect((await h.nextPause(before)).top?.line).toBe(5)
    await h.sessions.setBreakpoints(null, root, 'server.js', [{ line: 6, enabled: true, condition: 'i === 3' }])
    const mark = h.pausedCount()
    await h.sessions.control(stop.id, 'continue')
    const conditional = await h.nextPause(mark)
    const frame2 = (await h.sessions.stack(conditional.id, 0)).frames[0]
    expect((await h.sessions.evaluate(conditional.id, frame2.id, 'i', 'watch')).value).toBe('3')
    await h.sessions.setBreakpoints(null, root, 'server.js', [])
    await h.sessions.control(conditional.id, 'continue')
    expect(await request).toBe('sum=10')
    await h.runs.stop(outcome.app.id)
    await expect.poll(() => get(`http://127.0.0.1:${port}/sum/1`).then(() => 'up', () => 'down'), { timeout: 15_000 }).toBe('down')
  }, 300_000)

  it('debugs a Python script with debugpy', async () => {
    await h.install('debugpy')
    const root = await tempProject('py')
    await write(root, 'main.py', `def total(n):
    result = 0
    for i in range(1, n + 1):
        result += i
    return result


print("start", flush=True)
print("sum=" + str(total(4)), flush=True)
`)
    await h.sessions.setBreakpoints(null, root, 'main.py', [{ line: 4, enabled: true }])
    const outcome = await h.runs.run(root, 'main.py#python', 'debug')
    expect(outcome).toMatchObject({ ok: true })
    if (!outcome.ok) return
    const startPauses = h.pausedCount()
    const stop = await h.nextPause(startPauses)
    expect(stop.top).toMatchObject({ file: 'main.py', line: 4 })
    const frame = (await h.sessions.stack(stop.id, 0)).frames[0]
    const scopes = await h.sessions.scopes(stop.id, frame.id)
    const locals = await h.sessions.variables(stop.id, scopes[0].ref, 0)
    expect(locals.items.find((item) => item.name === 'n')?.value).toBe('4')
    const before = h.pausedCount()
    await h.sessions.control(stop.id, 'stepOver')
    expect((await h.nextPause(before)).top?.line).toBe(3)
    await h.sessions.setBreakpoints(null, root, 'main.py', [{ line: 4, enabled: true, condition: 'i == 3' }])
    const mark = h.pausedCount()
    await h.sessions.control(stop.id, 'continue')
    const conditional = await h.nextPause(mark)
    const frame2 = (await h.sessions.stack(conditional.id, 0)).frames[0]
    expect((await h.sessions.evaluate(conditional.id, frame2.id, 'i', 'watch')).value).toBe('3')
    await h.sessions.setBreakpoints(null, root, 'main.py', [])
    await h.sessions.control(conditional.id, 'continue')
    await expect.poll(() => h.outputOf(outcome.app), { timeout: 30_000 }).toContain('sum=10')
    await h.runs.stop(outcome.app.id)
  }, 300_000)

  it('applies a Hot Reload edit with dotnet watch, reports a rude edit, and keeps debug off the same project', async () => {
    const { root, port } = await webProject()
    const program = (greeting: string, sig = ''): string => `var builder = WebApplication.CreateBuilder(args);
var app = builder.Build();
app.MapGet("/", () => Hello(${sig ? '1' : ''}));
app.Run("http://127.0.0.1:${port}");
static string Hello(${sig}) { return "${greeting}"; }
`
    await write(root, 'src/Shop.Api/Program.cs', program('one'))
    const config = 'src/Shop.Api/Shop.Api.csproj#http'
    const outcome = await h.runs.run(root, config, 'hot')
    expect(outcome).toMatchObject({ ok: true })
    if (!outcome.ok) return
    await expect.poll(() => h.outputOf(outcome.app), { timeout: 120_000, interval: 200 }).toContain('Now listening')
    await expect.poll(() => h.runs.list().find((item) => item.id === outcome.app.id)?.status, { timeout: 20_000 }).toBe('running')
    expect(await get(`http://127.0.0.1:${port}/`)).toBe('one')
    expect(await h.runs.run(root, config, 'debug')).toMatchObject({ ok: false, kind: 'error', message: expect.stringContaining('Hot Reload') })
    const hotEvents = (): string[] => h.events.flatMap((event) => (event.type === 'hot' ? [event.hot.outcome] : []))
    await write(root, 'src/Shop.Api/Program.cs', program('two'))
    await expect.poll(hotEvents, { timeout: 60_000, interval: 200 }).toContain('applied')
    const applied = h.events.find((event) => event.type === 'hot' && event.hot.outcome === 'applied')
    expect(applied).toMatchObject({ hot: { appId: outcome.app.id, ms: expect.any(Number) } })
    await expect.poll(() => get(`http://127.0.0.1:${port}/`), { timeout: 20_000 }).toBe('two')
    await write(root, 'src/Shop.Api/Program.cs', program('three', 'int x'))
    await expect.poll(hotEvents, { timeout: 60_000, interval: 200 }).toContain('cannot-apply')
    await h.runs.stop(outcome.app.id)
    await expect.poll(() => get(`http://127.0.0.1:${port}/`).then(() => 'up', () => 'down'), { timeout: 20_000 }).toBe('down')
  }, 600_000)

  it('builds one project once at a time when two profiles start together', async () => {
    const { root, port } = await webProject()
    const other = await freePort()
    await write(root, 'src/Shop.Api/Properties/launchSettings.json', JSON.stringify({ profiles: {
      http: { commandName: 'Project', applicationUrl: `http://127.0.0.1:${port}` },
      second: { commandName: 'Project', applicationUrl: `http://127.0.0.1:${other}` }
    } }))
    await write(root, 'src/Shop.Api/Program.cs', PROGRAM(port).replace(`app.Run("http://127.0.0.1:${port}");`, 'app.Run();'))
    const [first, second] = await Promise.all([
      h.runs.run(root, 'src/Shop.Api/Shop.Api.csproj#http', 'run'),
      h.runs.run(root, 'src/Shop.Api/Shop.Api.csproj#second', 'debug')
    ])
    expect(first).toMatchObject({ ok: true })
    expect(second).toMatchObject({ ok: true })
    await expect.poll(() => get(`http://127.0.0.1:${port}/sum/2`), { timeout: 60_000, interval: 300 }).toBe('sum=3')
    await expect.poll(() => get(`http://127.0.0.1:${other}/sum/2`), { timeout: 60_000, interval: 300 }).toBe('sum=3')
    await h.runs.stopAll(root)
  }, 600_000)
})

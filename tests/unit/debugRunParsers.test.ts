import { describe, expect, it } from 'vitest'
import { createBuildLane, createWatchTracker, parseBuildProblems, parseWatchLine, portOf, rewritePort, urlFromOutput } from '../../src/main/debug/runParsers'

describe('build output', () => {
  it('turns compiler lines into repo-relative problems and drops repeats', () => {
    const root = process.platform === 'win32' ? 'D:\\repo' : '/repo'
    const sep = process.platform === 'win32' ? '\\' : '/'
    const line = `${root}${sep}src${sep}Api${sep}Orders.cs(42,17): error CS1002: ; expected [${root}${sep}src${sep}Api${sep}Api.csproj]`
    const problems = parseBuildProblems(`${line}\n${line}\n  3>src/A.cs(9,1): warning CS0168: The variable 'e' is declared but never used\nBuild FAILED.`, root)
    expect(problems).toEqual([
      { file: 'src/Api/Orders.cs', line: 42, column: 17, severity: 'error', code: 'CS1002', message: '; expected' },
      { file: 'src/A.cs', line: 9, column: 1, severity: 'warning', code: 'CS0168', message: "The variable 'e' is declared but never used" }
    ])
  })
})

describe('dotnet watch output', () => {
  it('reads applied, cannot apply, building and ready lines', () => {
    expect(parseWatchLine('dotnet watch \u{1F525} Hot reload of changes succeeded.')).toEqual({ kind: 'applied' })
    expect(parseWatchLine('dotnet watch \u231A Unable to apply hot reload because of a rude edit.')?.kind).toBe('cannot-apply')
    expect(parseWatchLine('dotnet watch \u{1F528} Building...')).toEqual({ kind: 'building' })
    expect(parseWatchLine('dotnet watch \u{1F680} Started')).toEqual({ kind: 'ready' })
    expect(parseWatchLine('dotnet watch \u{1F525} C# and Razor changes applied in 1706ms.')).toEqual({ kind: 'applied', ms: 1706 })
    expect(parseWatchLine('dotnet watch \u{1F525} Restart is needed to apply the changes.')?.kind).toBe('cannot-apply')
    expect(parseWatchLine('dotnet watch \u231A File updated: .\\Program.cs')).toEqual({ kind: 'changed', file: '.\\Program.cs' })
    expect(parseWatchLine('dotnet watch \u{1F4A1} Press Ctrl+R to restart.')).toBeNull()
    expect(parseWatchLine('Hello from the app')).toBeNull()
  })
  it('measures the time from the file change to the applied edit', () => {
    let clock = 1000
    const track = createWatchTracker('a1', () => clock)
    expect(track('dotnet watch \u231A File changed: src/Orders.cs')).toBeNull()
    clock = 1180
    expect(track('dotnet watch \u{1F525} Hot reload of changes succeeded.')).toMatchObject({ appId: 'a1', outcome: 'applied', ms: 180, file: 'src/Orders.cs' })
  })
})

describe('ports and addresses', () => {
  it('finds the first local address in output', () => {
    expect(urlFromOutput('info: Now listening on: http://localhost:5141')).toBe('http://localhost:5141')
    expect(urlFromOutput('\u001b[32m  Local:\u001b[0m http://localhost:5173/')).toBe('http://localhost:5173/')
    expect(urlFromOutput('nothing here')).toBeUndefined()
    expect(portOf('https://localhost:7141')).toBe(7141)
  })
  it('moves a configuration to the next port', () => {
    expect(rewritePort({ kind: 'net', url: 'https://localhost:7141', args: 'run', command: 'dotnet' }, 7142)).toEqual({ env: { ASPNETCORE_URLS: 'https://localhost:7142', DOTNET_URLS: 'https://localhost:7142' }, args: 'run', url: 'https://localhost:7142' })
    expect(rewritePort({ kind: 'node', url: 'http://localhost:5173', args: 'run dev', command: 'npm' }, 5174)).toMatchObject({ env: { PORT: '5174' }, args: 'run dev -- --port 5174', url: 'http://localhost:5174' })
    expect(rewritePort({ kind: 'node', url: 'http://localhost:4000', args: 'run start -- --port 4000', command: 'npm' }, 4001).args).toBe('run start -- --port 4001')
  })
})

describe('build lane', () => {
  it('never runs two jobs of one checkout at once, but lets other checkouts go', async () => {
    const lane = createBuildLane()
    const log: string[] = []
    const job = (name: string, ms: number) => async () => { log.push(`+${name}`); await new Promise((resolve) => setTimeout(resolve, ms)); log.push(`-${name}`) }
    await Promise.all([lane.run('a', job('1', 30)), lane.run('a', job('2', 5)), lane.run('b', job('3', 5))])
    expect(log.indexOf('-1')).toBeLessThan(log.indexOf('+2'))
    expect(log.indexOf('+3')).toBeLessThan(log.indexOf('-1'))
  })
  it('releases the lane when a job throws', async () => {
    const lane = createBuildLane()
    await expect(lane.run('a', async () => { throw new Error('x') })).rejects.toThrow('x')
    await expect(lane.run('a', async () => 5)).resolves.toBe(5)
  })
})

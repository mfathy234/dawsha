import { describe, expect, it } from 'vitest'
import { portUrl } from '../../src/shared/devPorts'
import { createDevPorts, PROCESS_CHANGED } from '../../src/main/devPorts'
import { buildDevPorts, canOfferStop, lineageOf, conflictsOf, descendantsOf, displayName, formatUptime, parseLsof, parseNetstat, parsePs, parseSs, parseWindowsProcesses, portInUse, stoppable, systemNoise, visiblePorts, type ProcInfo } from '../../src/shared/devPorts'

const NETSTAT = `
Active Connections

  Proto  Local Address          Foreign Address        State           PID
  TCP    0.0.0.0:135            0.0.0.0:0              LISTENING       1180
  TCP    0.0.0.0:5173           0.0.0.0:0              LISTENING       18420
  TCP    127.0.0.1:3000         0.0.0.0:0              LISTENING       9001
  TCP    127.0.0.1:3000         127.0.0.1:51000        ESTABLISHED     9001
  TCP    192.168.1.5:8081       0.0.0.0:0              LISTENING       777
  TCP    [::]:5173              [::]:0                 LISTENING       18420
  TCP    [::1]:8080             [::]:0                 LISTENING       9344
  TCP    [fe80::1%12]:9000      [::]:0                 LISTENING       55
  UDP    0.0.0.0:5353           *:*                                    2200
`

describe('parseNetstat', () => {
  const rows = parseNetstat(NETSTAT)
  it('keeps only listening TCP rows', () => {
    expect(rows.map(row => row.port)).toEqual([135, 3000, 5173, 8080, 8081, 9000])
  })
  it('merges IPv4 and IPv6 rows of one server', () => {
    expect(rows.filter(row => row.port === 5173)).toEqual([{ port: 5173, pid: 18420, host: 'any' }])
  })
  it('classifies the bind address', () => {
    expect(rows.find(row => row.port === 3000)?.host).toBe('loopback')
    expect(rows.find(row => row.port === 8080)?.host).toBe('loopback')
    expect(rows.find(row => row.port === 8081)?.host).toBe('other')
    expect(rows.find(row => row.port === 9000)?.host).toBe('other')
  })
  it('reads a port held by two processes as two rows', () => {
    expect(parseNetstat('  TCP    127.0.0.1:80  0.0.0.0:0  LISTENING  1\r\n  TCP    [::]:80  [::]:0  LISTENING  2\r\n').map(row => row.pid)).toEqual([1, 2])
  })
  it('reads a localised state word', () => {
    const german = '  TCP    0.0.0.0:5173          0.0.0.0:0              ABHÖREN         18420\r\n  TCP    [::]:3000             [::]:0                 ABHÖREN         9001\r\n  TCP    127.0.0.1:3000        127.0.0.1:51000        HERGESTELLT     9001\r\n'
    const french = "  TCP    0.0.0.0:8080          0.0.0.0:0              À l'écoute      777\r\n  TCP    0.0.0.0:8081          0.0.0.0:0              ÉCOUTE          778\r\n  UDP    0.0.0.0:5353          *:*                                    2200\r\n"
    expect(parseNetstat(german)).toEqual([{ port: 3000, pid: 9001, host: 'any' }, { port: 5173, pid: 18420, host: 'any' }])
    expect(parseNetstat(french).map(row => [row.port, row.pid])).toEqual([[8080, 777], [8081, 778]])
  })
  it('returns nothing for noise', () => {
    expect(parseNetstat('')).toEqual([])
    expect(parseNetstat('garbage LISTENING')).toEqual([])
  })
})

const LSOF = `COMMAND     PID USER   FD   TYPE             DEVICE SIZE/OFF NODE NAME
node      18420 me   23u  IPv6 0x1234      0t0  TCP *:5173 (LISTEN)
node      18420 me   24u  IPv4 0x1235      0t0  TCP 127.0.0.1:5173 (LISTEN)
java       9344 me   40u  IPv6 0x1236      0t0  TCP [::1]:8080 (LISTEN)
rapportd    612 me    8u  IPv4 0x1237      0t0  TCP *:49152 (LISTEN)
Google\\x20Chrome 900 me 10u IPv4 0x1 0t0 TCP 10.0.0.2:9222 (LISTEN)
`

describe('parseLsof', () => {
  it('reads ports and pids, merging repeats', () => {
    expect(parseLsof(LSOF)).toEqual([
      { port: 5173, pid: 18420, host: 'any' },
      { port: 8080, pid: 9344, host: 'loopback' },
      { port: 9222, pid: 900, host: 'other' },
      { port: 49152, pid: 612, host: 'any' }
    ])
  })
})

describe('parseSs', () => {
  it('reads the pid out of users:()', () => {
    const text = 'LISTEN 0 511 127.0.0.1:3000 0.0.0.0:* users:(("node",pid=4242,fd=20))\nLISTEN 0 128 [::]:22 [::]:*\n'
    expect(parseSs(text)).toEqual([{ port: 3000, pid: 4242, host: 'loopback' }])
  })
})

describe('parsePs', () => {
  it('reads pid, parent, start time and command', () => {
    const rows = parsePs('  123     1 Mon Dec 14 10:00:00 2026 /usr/local/bin/node /app/node_modules/.bin/vite --port 5173\n  7   123 Tue Dec 15 09:30:05 2026 -zsh\nnot a row\n')
    expect(rows).toHaveLength(2)
    expect(rows[0]).toMatchObject({ pid: 123, ppid: 1, name: 'node' })
    expect(rows[0].startedAt).toBe(new Date(2026, 11, 14, 10, 0, 0).getTime())
    expect(rows[1].name).toBe('-zsh')
  })
})

describe('parseWindowsProcesses', () => {
  it('accepts one object or a list and drops bad rows', () => {
    expect(parseWindowsProcesses('{"pid":4,"ppid":0,"name":"System","cmd":"","started":0}')).toEqual([{ pid: 4, ppid: 0, name: 'System', command: '', startedAt: null }])
    expect(parseWindowsProcesses('[{"pid":1,"ppid":0,"name":"a","cmd":"x","started":5},{"pid":"x"},null]')).toHaveLength(1)
    expect(parseWindowsProcesses('not json')).toEqual([])
  })
})

const proc = (pid: number, ppid: number, name: string, command = name, startedAt: number | null = 1000 + pid): ProcInfo => ({ pid, ppid, name, command, startedAt })

it('keeps managed Angular and Blazor servers visible without revealing other app helpers', () => {
  const ports = buildDevPorts({
    selfPid: 1, roots: [],
    processes: [proc(1, 0, 'Dawsha'), proc(2, 1, 'npm'), proc(3, 2, 'node', 'node ng.js serve'), proc(4, 1, 'dotnet'), proc(5, 4, 'Client.exe'), proc(6, 1, 'helper')],
    listeners: [ [3, 4201], [5, 5111], [5, 7123], [6, 9999] ].map(([pid, port]) => ({ pid, port, host: 'loopback' })),
    runs: [
      { pid: 2, id: 'a', projectId: 'p', name: 'serve', output: 'Local: https://localhost:4201/' },
      { pid: 4, id: 'b', projectId: 'p', name: 'Client', framework: 'Blazor', output: 'Now listening on: http://localhost:5111\nNow listening on: https://localhost:7123' }
    ]
  })
  expect(visiblePorts(ports, false).map(p => p.name)).toEqual(['Angular', 'Blazor', 'Blazor'])
  expect(ports.slice(0,3).map(p => portUrl(p))).toEqual(['https://localhost:4201', 'http://localhost:5111', 'https://localhost:7123'])
  expect(ports[2].run?.id).toBe('b')
})

it('uses TLS for an IPv6 loopback HTTPS listener', () => {
  const [port] = buildDevPorts({ selfPid: 1, roots: [],
    processes: [proc(91, 0, 'dotnet', 'dotnet run --urls https://[::1]:7443')],
    listeners: [{ pid: 91, port: 7443, host: 'loopback' }] })
  expect(portUrl(port)).toBe('https://localhost:7443')
})

describe('displayName', () => {
  it('names the tool behind node', () => {
    expect(displayName(proc(1, 0, 'node.exe', '"C:\\Program Files\\nodejs\\node.exe" C:\\app\\node_modules\\vite\\bin\\vite.js --port 5173'))).toBe('vite')
    expect(displayName(proc(1, 0, 'node', 'node /app/node_modules/.bin/next dev'))).toBe('next')
    expect(displayName(proc(1, 0, 'node.exe', 'node server.js'))).toBe('node')
    expect(displayName(proc(1, 0, 'java.exe', 'java -jar gateway.jar'))).toBe('java')
    expect(displayName(undefined)).toBe('Unknown')
  })
})

describe('ownership', () => {
  const table = [proc(10, 1, 'Dawsha.exe'), proc(20, 10, 'cmd.exe'), proc(30, 20, 'npm.cmd'), proc(40, 30, 'node.exe', 'node vite.js'), proc(50, 10, 'cmd.exe'), proc(60, 1, 'node.exe'), proc(70, 10, 'cloudflared.exe'), proc(80, 1, 'svchost.exe')]
  const listeners = [{ port: 5173, pid: 40, host: 'loopback' as const }, { port: 3000, pid: 60, host: 'loopback' as const }, { port: 7001, pid: 70, host: 'loopback' as const }, { port: 8000, pid: 80, host: 'any' as const }, { port: 9100, pid: 999, host: 'any' as const }]
  const ports = buildDevPorts({ listeners, processes: table, roots: [{ tabId: 'tab-a', pid: 20 }, { tabId: 'tab-b', pid: 50 }], selfPid: 10 })
  const by = (port: number) => ports.find(item => item.port === port)!

  it('finds the session through the parent chain', () => {
    expect(by(5173)).toMatchObject({ tabId: 'tab-a', name: 'vite', noise: null })
  })
  it('puts an unrelated process outside Dawsha', () => {
    expect(by(3000)).toMatchObject({ tabId: null, noise: null })
  })
  it('marks Dawsha own helpers, system services and unknown pids', () => {
    expect(by(7001).noise).toBe('dawsha')
    expect(by(8000).noise).toBe('system')
    expect(by(9100)).toMatchObject({ tabId: null, name: 'Unknown' })
  })
  it('does not trust a parent pid that started after its child (reused pid)', () => {
    const reused = [proc(20, 10, 'cmd.exe', 'cmd', 5000), proc(40, 20, 'node.exe', 'node', 1000)]
    const result = buildDevPorts({ listeners: [{ port: 5173, pid: 40, host: 'loopback' }], processes: reused, roots: [{ tabId: 'tab-a', pid: 20 }], selfPid: 1 })
    expect(result[0].tabId).toBeNull()
  })
  it('survives a cycle in the table', () => {
    const loop = [proc(1, 2, 'a'), proc(2, 1, 'b')]
    expect(buildDevPorts({ listeners: [{ port: 4000, pid: 1, host: 'any' }], processes: loop, roots: [], selfPid: 99 })[0].tabId).toBeNull()
  })
  it('collects descendants children first', () => {
    expect(descendantsOf(20, table)).toEqual([40, 30])
  })
  it('skips a descendant that started before its parent (reused pid)', () => {
    const rows = [proc(20, 1, 'cmd', 'cmd', 5000), proc(30, 20, 'npm', 'npm', 6000), proc(31, 20, 'old', 'old', 100)]
    expect(descendantsOf(20, rows)).toEqual([30])
  })
})

describe('noise filter', () => {
  it('hides well-known, high and non-local ports', () => {
    expect(systemNoise(80, 'nginx', 'any')).toBe('system')
    expect(systemNoise(5040, 'svchost', 'any')).toBe('system')
    expect(systemNoise(50000, 'node', 'any')).toBe('system')
    expect(systemNoise(5173, 'node', 'other')).toBe('other-host')
    expect(systemNoise(5173, 'node', 'loopback')).toBeNull()
    expect(systemNoise(5432, 'postgres', 'any')).toBeNull()
  })
  it('shows everything only when asked', () => {
    const ports = buildDevPorts({ listeners: [{ port: 80, pid: 1, host: 'any' }, { port: 5173, pid: 2, host: 'any' }], processes: [], roots: [], selfPid: 99 })
    expect(visiblePorts(ports, false).map(item => item.port)).toEqual([5173])
    expect(visiblePorts(ports, true)).toHaveLength(2)
  })
})

describe('stoppable', () => {
  const base = { port: 5173, pid: 40, name: 'vite', command: '', startedAt: null, host: 'any' as const, tabId: null, noise: null }
  it('refuses Dawsha, every ancestor and system pids', () => {
    expect(stoppable(base, 10, [10, 9, 8])).toBe(true)
    expect(stoppable({ ...base, pid: 10 }, 10, [9])).toBe(false)
    expect(stoppable({ ...base, pid: 9 }, 10, [9, 8])).toBe(false)
    expect(stoppable({ ...base, pid: 8 }, 10, [9, 8])).toBe(false)
    expect(stoppable({ ...base, pid: 4 }, 10, [9])).toBe(false)
    expect(stoppable({ ...base, noise: 'dawsha' }, 10, [9])).toBe(false)
  })
  it('refuses and hides Stop for system noise', () => {
    expect(stoppable({ ...base, noise: 'system' }, 10, [9])).toBe(false)
    expect(canOfferStop({ pid: 40, noise: 'system' })).toBe(false)
    expect(canOfferStop({ pid: 40, noise: 'other-host' })).toBe(true)
    expect(canOfferStop({ pid: 40, noise: null })).toBe(true)
  })
  it('lists every ancestor of a pid', () => {
    const byPid = new Map([proc(10, 1, 'a'), proc(20, 10, 'b'), proc(30, 20, 'c')].map(item => [item.pid, item]))
    expect(lineageOf(30, byPid)).toEqual([30, 20, 10])
  })
})

describe('portInUse', () => {
  it('reads common messages', () => {
    expect(portInUse('Error: listen EADDRINUSE: address already in use :::5173')).toBe(5173)
    expect(portInUse('Error: listen EADDRINUSE: address already in use 127.0.0.1:8080\n  at Server.setupListenHandle')).toBe(8080)
    expect(portInUse('Port 3000 is already in use')).toBe(3000)
    expect(portInUse('\u001b[31mError\u001b[0m: Port 4321 is in use, trying another one')).toBe(4321)
    expect(portInUse('Failed to bind to http://localhost:5000: address already in use')).toBe(5000)
    expect(portInUse('all good on port 5173')).toBeNull()
  })
  it('ignores clock times', () => {
    expect(portInUse('[10:42:17] Error: listen EADDRINUSE: address already in use :::5173')).toBe(5173)
    expect(portInUse('10:42:17.123 address already in use 127.0.0.1:8080')).toBe(8080)
    expect(portInUse('12:00:01 Failed to bind to http://localhost:5000: address already in use')).toBe(5000)
    expect(portInUse('12:00:01 EADDRINUSE')).toBeNull()
  })
})

describe('conflictsOf', () => {
  const ports = buildDevPorts({ listeners: [{ port: 5173, pid: 40, host: 'any' }], processes: [proc(20, 1, 'cmd'), proc(40, 20, 'node')], roots: [{ tabId: 'a', pid: 20 }, { tabId: 'b', pid: 99 }], selfPid: 1 })
  it('reports a tab that wanted a port another holds', () => {
    expect(conflictsOf([{ tabId: 'b', port: 5173, at: 1000 }], ports, 2000)).toEqual([{ port: 5173, tabId: 'b', holderPid: 40 }])
  })
  it('drops stale, own and freed ports', () => {
    expect(conflictsOf([{ tabId: 'b', port: 5173, at: 0 }], ports, 11 * 60_000)).toEqual([])
    expect(conflictsOf([{ tabId: 'a', port: 5173, at: 1000 }], ports, 2000)).toEqual([])
    expect(conflictsOf([{ tabId: 'b', port: 6000, at: 1000 }], ports, 2000)).toEqual([])
  })
})

describe('formatUptime', () => {
  it('shows the two largest units', () => {
    expect(formatUptime(45_000)).toBe('45s')
    expect(formatUptime(5 * 60_000)).toBe('5m')
    expect(formatUptime(72 * 60_000)).toBe('1h 12m')
    expect(formatUptime((3 * 24 + 4) * 3_600_000)).toBe('3d 4h')
  })
})

const HEADER = 'COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME\n'
const lsofRow = (pid: number, port: number): string => `node ${pid} me 23u IPv4 0x1 0t0 TCP 127.0.0.1:${port} (LISTEN)\n`
const psRow = (pid: number, ppid: number, start: string, command: string): string => `${pid} ${ppid} ${start} ${command}\n`
const T1 = 'Mon Dec 14 10:00:00 2026'
const T2 = 'Mon Dec 14 11:00:00 2026'

interface Rig { calls: string[]; setLsof(text: string): void; setPs(text: string): void; setSs(text: string): void; kills: Array<[number, string | number]> }

function rig(platform: NodeJS.Platform = 'linux') {
  let lsof = HEADER
  let ps = ''
  let ss = ''
  const calls: string[] = []
  const kills: Array<[number, string | number]> = []
  const api = createDevPorts({
    roots: () => [],
    selfPid: 100,
    selfParentPid: 99,
    platform,
    graceMs: 0,
    run: async file => {
      calls.push(file)
      if (file === 'lsof') return { stdout: lsof }
      if (file === 'ps') return { stdout: ps }
      if (file === 'ss') return { stdout: ss }
      return { stdout: '' }
    },
    kill: (pid, signal) => { kills.push([pid, signal]); if (signal === 0) throw new Error('gone') }
  })
  const handle: Rig = { calls, kills, setLsof: text => { lsof = text }, setPs: text => { ps = text }, setSs: text => { ss = text } }
  return { api, ...handle, handle }
}

describe('dev ports service', () => {
  it('stop reads the process table fresh and kills the current descendants', async () => {
    const r = rig()
    r.setLsof(HEADER + lsofRow(40, 5173))
    r.setPs(psRow(40, 1, T1, 'node vite.js') + psRow(41, 40, T1, 'esbuild'))
    const first = await r.api.read()
    if (!first.ok) throw new Error('scan failed')
    r.setPs(psRow(40, 1, T1, 'node vite.js') + psRow(41, 40, T1, 'esbuild') + psRow(42, 40, T1, 'worker'))
    const before = r.calls.filter(call => call === 'ps').length
    const result = await r.api.stop(40, 5173, first.ports[0].startedAt)
    expect(result).toEqual({ ok: true })
    expect(r.calls.filter(call => call === 'ps').length).toBe(before + 1)
    expect(r.kills.filter(([, signal]) => signal === 'SIGTERM').map(([pid]) => pid).sort()).toEqual([40, 41, 42])
  })

  it('stop leaves out a reused pid that started before its parent', async () => {
    const r = rig()
    r.setLsof(HEADER + lsofRow(40, 5173))
    r.setPs(psRow(40, 1, T2, 'node vite.js') + psRow(41, 40, T2, 'child') + psRow(77, 40, T1, 'unrelated'))
    const first = await r.api.read()
    if (!first.ok) throw new Error('scan failed')
    await r.api.stop(40, 5173, first.ports[0].startedAt)
    expect(r.kills.filter(([, signal]) => signal === 'SIGTERM').map(([pid]) => pid).sort()).toEqual([40, 41])
  })

  it('stop refuses a process whose start time changed', async () => {
    const r = rig()
    r.setLsof(HEADER + lsofRow(40, 5173))
    r.setPs(psRow(40, 1, T1, 'node vite.js'))
    const first = await r.api.read()
    if (!first.ok) throw new Error('scan failed')
    const seen = first.ports[0].startedAt
    r.setPs(psRow(40, 1, T2, 'node other.js'))
    expect(await r.api.stop(40, 5173, seen)).toEqual({ ok: false, error: PROCESS_CHANGED })
    expect(await r.api.stop(40, 5173, null)).toEqual({ ok: false, error: PROCESS_CHANGED })
    expect(r.kills).toEqual([])
  })

  it('stop refuses system noise, Dawsha and every ancestor of Dawsha', async () => {
    const r = rig()
    r.setLsof(HEADER + lsofRow(40, 80) + lsofRow(100, 6000) + lsofRow(98, 6001) + lsofRow(99, 6002) + lsofRow(55, 6003))
    r.setPs(psRow(98, 1, T1, 'launcher') + psRow(99, 98, T1, 'shell') + psRow(100, 99, T1, 'Dawsha') + psRow(40, 1, T1, 'nginx') + psRow(55, 1, T1, 'node app.js'))
    const first = await r.api.read()
    if (!first.ok) throw new Error('scan failed')
    const startOf = (port: number) => first.ports.find(item => item.port === port)!.startedAt
    for (const [pid, port] of [[40, 80], [100, 6000], [98, 6001], [99, 6002]] as const) {
      const out = await r.api.stop(pid, port, startOf(port))
      expect(out.ok).toBe(false)
    }
    expect(r.kills).toEqual([])
    expect((await r.api.stop(55, 6003, startOf(6003))).ok).toBe(true)
  })

  it('stop validates its input', async () => {
    const r = rig()
    for (const args of [['1', 5173], [0, 5173], [40, 0], [40, 70000], [1.5, 5173], [40, 5173, "x"], [Number.MAX_SAFE_INTEGER, 5173]] as unknown[][]) {
      expect(await r.api.stop(args[0], args[1], args[2])).toEqual({ ok: false, error: 'Invalid request.' })
    }
    expect(r.calls).toEqual([])
  })

  it('does not respawn the process query while an unknown pid stays unknown', async () => {
    let clock = 1_000_000
    const calls: string[] = []
    const api = createDevPorts({
      roots: () => [], selfPid: 1, selfParentPid: 0, platform: 'linux', now: () => clock,
      run: async file => { calls.push(file); return { stdout: file === 'lsof' ? HEADER + lsofRow(40, 5173) + lsofRow(500, 5174) : psRow(40, 1, T1, 'node') } }
    })
    const psCount = () => calls.filter(call => call === 'ps').length
    await api.read(true)
    expect(psCount()).toBe(1)
    clock += 3000
    await api.read(true)
    clock += 3000
    await api.read(true)
    expect(psCount()).toBe(1)
    clock += 15_000
    await api.read(true)
    expect(psCount()).toBe(2)
    clock += 10_000
    await api.read(true)
    expect(psCount()).toBe(2)
    clock += 50_000
    await api.read(true)
    expect(psCount()).toBe(3)
  })

  it('rereads at once when a new unknown pid shows up', async () => {
    let clock = 1_000_000
    let text = HEADER + lsofRow(40, 5173)
    const calls: string[] = []
    const api = createDevPorts({
      roots: () => [], selfPid: 1, selfParentPid: 0, platform: 'linux', now: () => clock,
      run: async file => { calls.push(file); return { stdout: file === 'lsof' ? text : psRow(40, 1, T1, 'node') } }
    })
    await api.read(true)
    clock += 1000
    text += lsofRow(600, 5175)
    await api.read(true)
    expect(calls.filter(call => call === 'ps').length).toBe(2)
  })

  it('a forced read waits for the running scan and runs a new one', async () => {
    const releases: Array<() => void> = []
    let lsofCalls = 0
    const api = createDevPorts({
      roots: () => [], selfPid: 1, selfParentPid: 0, platform: 'linux',
      run: async file => {
        if (file === 'lsof') { lsofCalls++; await new Promise<void>(resolve => { releases.push(resolve) }); return { stdout: HEADER } }
        return { stdout: '' }
      }
    })
    const slow = api.read()
    const forced = api.read(true)
    await new Promise(resolve => setTimeout(resolve, 5))
    expect(lsofCalls).toBe(1)
    releases[0]()
    await slow
    await new Promise(resolve => setTimeout(resolve, 5))
    expect(lsofCalls).toBe(2)
    releases[1]()
    await forced
  })

  it('falls back to ss on Linux when lsof lists nothing', async () => {
    const r = rig()
    r.setLsof(HEADER)
    r.setSs('LISTEN 0 511 127.0.0.1:3000 0.0.0.0:* users:(("node",pid=4242,fd=20))\n')
    const result = await r.api.read(true)
    expect(result.ok && result.ports.map(item => item.port)).toEqual([3000])
    expect(r.calls).toContain('ss')
  })

  it('does not call ss on macOS', async () => {
    const r = rig('darwin')
    r.setLsof(HEADER)
    const result = await r.api.read(true)
    expect(result.ok && result.ports).toEqual([])
    expect(r.calls).not.toContain('ss')
  })
})

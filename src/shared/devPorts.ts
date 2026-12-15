/** Dev ports: what listens on this computer, which Dawsha session started it, and what to hide as noise. Pure, so main and the views share it. */

export type ListenHost = 'loopback' | 'any' | 'other'

/** One listening socket as a scanner read it. */
export interface Listener {
  port: number
  pid: number
  host: ListenHost
}

/** One process from the process table. */
export interface ProcInfo {
  pid: number
  ppid: number
  name: string
  command: string
  /** Epoch milliseconds, or null when the table does not say. */
  startedAt: number | null
}

/** Why a port is hidden unless the owner chooses to see it. */
export type PortNoise = 'system' | 'dawsha' | 'other-host'

export interface RunPortRoot {
  pid: number
  id: string
  projectId: string
  name: string
  output: string
  framework?: string
}

export interface DevPort {
  run?: Pick<RunPortRoot, 'id' | 'projectId' | 'name'>
  https?: boolean
  port: number
  pid: number
  name: string
  command: string
  startedAt: number | null
  host: ListenHost
  /** The terminal tab whose process tree holds this port; null for a process outside Dawsha. */
  tabId: string | null
  noise: PortNoise | null
}

/** A session that printed an address-in-use error for a port another process holds. */
export interface PortConflict {
  port: number
  /** The terminal tab that wanted the port. */
  tabId: string
  holderPid: number
}

export type DevPortsResult =
  | { ok: true; at: number; ports: DevPort[]; conflicts: PortConflict[] }
  | { ok: false; error: string }

export type StopPortResult = { ok: true } | { ok: false; error: string }

export interface PtyRoot {
  tabId: string
  pid: number
}

export const MAX_COMMAND_LENGTH = 300
const MAX_CHAIN = 64
const FIRST_FREE_PORT = 1024
const LAST_REGISTERED_PORT = 49151

const hostOf = (address: string): ListenHost => {
  const bare = address.replace(/^\[|\]$/g, '').toLowerCase()
  if (bare === '*' || bare === '0.0.0.0' || bare === '::' || bare === '') return 'any'
  if (bare === '::1' || bare === 'localhost' || /^127\.\d+\.\d+\.\d+$/.test(bare) || bare === '::ffff:127.0.0.1') return 'loopback'
  return 'other'
}

const splitAddress = (value: string): { address: string; port: number } | null => {
  const at = value.lastIndexOf(':')
  if (at < 0) return null
  const port = Number(value.slice(at + 1))
  if (!Number.isInteger(port) || port < 1 || port > 65535) return null
  return { address: value.slice(0, at).replace(/%\w+$/, ''), port }
}

/** Joins rows that name one (port, pid): an IPv4 and an IPv6 row of the same server become one listener, and it is loopback only when every row is. */
export function mergeListeners(rows: readonly Listener[]): Listener[] {
  const merged = new Map<string, Listener>()
  for (const row of rows) {
    const key = `${row.port}:${row.pid}`
    const before = merged.get(key)
    if (!before) { merged.set(key, row); continue }
    const host: ListenHost = before.host === row.host ? row.host : before.host === 'any' || row.host === 'any' ? 'any' : 'other'
    merged.set(key, { ...before, host })
  }
  return [...merged.values()].sort((a, b) => a.port - b.port || a.pid - b.pid)
}

/** `netstat -ano`: TCP rows that listen, found by their wildcard foreign address so a localised state word ("ABHÖREN", "À l'écoute") does not matter. */
export function parseNetstat(text: string): Listener[] {
  const rows: Listener[] = []
  for (const line of text.split(/\r?\n/)) {
    const match = /^\s*TCP\s+(\S+)\s+(?:0\.0\.0\.0:0|\[::\]:0|\*:\*)\s+(?:\S.*?\s+)?(\d+)\s*$/i.exec(line)
    if (!match) continue
    const local = splitAddress(match[1])
    const pid = Number(match[2])
    if (local && pid > 0) rows.push({ port: local.port, pid, host: hostOf(local.address) })
  }
  return mergeListeners(rows)
}

/** `lsof -nP -iTCP -sTCP:LISTEN`: the NAME column reads `*:5173 (LISTEN)` or `127.0.0.1:3000 (LISTEN)`. */
export function parseLsof(text: string): Listener[] {
  const rows: Listener[] = []
  for (const line of text.split(/\r?\n/)) {
    const match = /^(\S+)\s+(\d+)\s+.*?\s(\S+:\d+)\s+\(LISTEN\)\s*$/.exec(line)
    if (!match) continue
    const local = splitAddress(match[3])
    if (local) rows.push({ port: local.port, pid: Number(match[2]), host: hostOf(local.address) })
  }
  return mergeListeners(rows)
}

/** `ss -ltnpH` where lsof is not installed: the process is `users:(("node",pid=1234,fd=20))`. */
export function parseSs(text: string): Listener[] {
  const rows: Listener[] = []
  for (const line of text.split(/\r?\n/)) {
    const match = /^LISTEN\s+\d+\s+\d+\s+(\S+)\s+\S+\s*(.*)$/.exec(line.trim())
    if (!match) continue
    const local = splitAddress(match[1])
    if (!local) continue
    for (const pid of match[2].matchAll(/pid=(\d+)/g)) rows.push({ port: local.port, pid: Number(pid[1]), host: hostOf(local.address) })
  }
  return mergeListeners(rows)
}

const baseName = (path: string): string => path.split(/[\\/]/).pop() ?? path

const firstToken = (command: string): string => {
  const quoted = /^\s*"([^"]+)"/.exec(command)
  return quoted ? quoted[1] : command.trim().split(/\s+/)[0] ?? ''
}

/** `ps -axo pid=,ppid=,lstart=,command=`: lstart is five fields ("Mon Dec 14 10:00:00 2026"), read as local time. */
export function parsePs(text: string): ProcInfo[] {
  const rows: ProcInfo[] = []
  for (const line of text.split(/\r?\n/)) {
    const match = /^\s*(\d+)\s+(\d+)\s+(\w{3}\s+\w{3}\s+\d{1,2}\s+\d{2}:\d{2}:\d{2}\s+\d{4})\s+(.*)$/.exec(line)
    if (!match) continue
    const started = Date.parse(match[3])
    const command = match[4].trim().slice(0, MAX_COMMAND_LENGTH)
    rows.push({ pid: Number(match[1]), ppid: Number(match[2]), name: baseName(firstToken(command)), command, startedAt: Number.isFinite(started) ? started : null })
  }
  return rows
}

/** The Windows process script prints `[{ pid, ppid, name, cmd, started }]`; one object when there is only one. */
export function parseWindowsProcesses(json: string): ProcInfo[] {
  let raw: unknown
  try { raw = JSON.parse(json) } catch { return [] }
  const items = Array.isArray(raw) ? raw : [raw]
  const rows: ProcInfo[] = []
  for (const item of items) {
    if (typeof item !== 'object' || item === null) continue
    const value = item as Record<string, unknown>
    if (!Number.isInteger(value.pid) || !Number.isInteger(value.ppid)) continue
    const name = typeof value.name === 'string' ? value.name : ''
    const command = typeof value.cmd === 'string' ? value.cmd.slice(0, MAX_COMMAND_LENGTH) : ''
    const started = typeof value.started === 'number' && value.started > 0 ? value.started : null
    rows.push({ pid: value.pid as number, ppid: value.ppid as number, name, command, startedAt: started })
  }
  return rows
}

/** The process a port belongs to, named for people: "vite" rather than "node.exe" when the command line says so. */
export function displayName(proc: Pick<ProcInfo, 'name' | 'command'> | undefined): string {
  if (!proc) return 'Unknown'
  const plain = proc.name.replace(/\.exe$/i, '')
  if (!/^(node|bun|deno|python3?|py|ruby|java|dotnet|npm|npx|pnpm|yarn)$/i.test(plain)) return plain || 'Unknown'
  const args = proc.command.replace(/^\s*(?:"[^"]*"|\S+)\s*/, '')
  const tool = /(?:^|[\\/\s"])(vite|next|nuxt|webpack-dev-server|webpack|astro|remix|svelte-kit|storybook|nodemon|ts-node|tsx|http-server|serve|live-server|parcel|ng|expo|uvicorn|gunicorn|flask|rails|puma|jekyll|hugo)(?:\.[cm]?js)?(?=["\s]|$)/i.exec(args)
  return tool ? tool[1].toLowerCase() : plain
}

const SYSTEM_NAMES = new Set([
  'system', 'svchost', 'lsass', 'services', 'wininit', 'spoolsv', 'wlanext', 'searchhost', 'sihost', 'dasHost'.toLowerCase(), 'mdnsresponder', 'rapportd', 'controlcenter', 'sharingd', 'identityservicesd',
  'airplayxpchelper', 'systemd', 'systemd-resolve', 'cupsd', 'avahi-daemon', 'sshd', 'launchd', 'remindd', 'universalaccessd', 'wsl', 'wslrelay', 'wslhost', 'vmmem', 'com.docker.backend', 'vpnkit'
])

const SYSTEM_PORTS = new Set([135, 139, 445, 1900, 3702, 5040, 5353, 5355, 5357, 5985, 5986, 7680, 47001])

const isSystemName = (name: string): boolean => SYSTEM_NAMES.has(name.replace(/\.exe$/i, '').toLowerCase())

/** Why a port is noise, or null when it looks like a developer's server. `dawsha` is decided by the caller, who knows Dawsha's own processes. */
export function systemNoise(port: number, name: string, host: ListenHost): PortNoise | null {
  if (port < FIRST_FREE_PORT || port > LAST_REGISTERED_PORT || SYSTEM_PORTS.has(port) || isSystemName(name)) return 'system'
  if (host === 'other') return 'other-host'
  return null
}

/** The first process of the chain from `pid` upward that satisfies `pick`, guarding against cycles and a reused pid (a parent that started after its child is not its parent). */
function ancestorWhere<T>(pid: number, byPid: ReadonlyMap<number, ProcInfo>, pick: (ancestor: number) => T | null): T | null {
  const seen = new Set<number>()
  let current = byPid.get(pid)
  for (let step = 0; current && step < MAX_CHAIN; step++) {
    const own = pick(current.pid)
    if (own !== null) return own
    if (seen.has(current.pid) || current.ppid <= 0) return null
    seen.add(current.pid)
    const parent = byPid.get(current.ppid)
    if (parent && parent.startedAt !== null && current.startedAt !== null && parent.startedAt > current.startedAt + 1000) return null
    current = parent
  }
  return null
}

/** The terminal tab whose shell is the listener or one of its ancestors. */
export function ownerTab(pid: number, byPid: ReadonlyMap<number, ProcInfo>, roots: readonly PtyRoot[]): string | null {
  const tabs = new Map(roots.map(root => [root.pid, root.tabId]))
  return ancestorWhere(pid, byPid, ancestor => tabs.get(ancestor) ?? null)
}

/** `pid` and every ancestor above it in the table, nearest first. */
export function lineageOf(pid: number, byPid: ReadonlyMap<number, ProcInfo>): number[] {
  const chain: number[] = []
  ancestorWhere(pid, byPid, ancestor => { chain.push(ancestor); return null })
  return chain
}

/** True when `pid` is Dawsha itself or runs under it. */
export function underPid(pid: number, root: number, byPid: ReadonlyMap<number, ProcInfo>): boolean {
  return ancestorWhere(pid, byPid, ancestor => ancestor === root ? true : null) === true
}

export interface BuildInput {
  listeners: readonly Listener[]
  processes: readonly ProcInfo[]
  roots: readonly PtyRoot[]
  runs?: readonly RunPortRoot[]
  /** Dawsha's own pid. */
  selfPid: number
}

/** Joins listeners with the process table into the list the views show. Hidden kinds stay in the list, marked, so the views decide. */
export function buildDevPorts({ listeners, processes, roots, runs = [], selfPid }: BuildInput): DevPort[] {
  const byPid = new Map(processes.map(proc => [proc.pid, proc]))
  return listeners.map((listener): DevPort => {
    const proc = byPid.get(listener.pid)
    const run = runs.length ? ancestorWhere(listener.pid, byPid, pid => runs.find(r => r.pid === pid) ?? null) : null
    const tool = displayName(proc)
    const name = run?.framework ?? (tool === 'ng' ? 'Angular' : /blazor/i.test(tool) ? 'Blazor · ' + tool : tool)
    const args = proc?.command ?? ''
    const address = new RegExp(String.raw`https://(?:localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1?\]):${listener.port}(?![0-9])`, 'i')
    const https = address.test(args) || !!(run && address.test(run.output.replace(/\x1b\[[0-9;]*m/g, ''))) ||
      (name === 'Angular' && /--ssl(?:=true)?(?:\s|$)/i.test(args) && !/--ssl\s+false/i.test(args))
    const tabId = ownerTab(listener.pid, byPid, roots)
    const own = !run && tabId === null && (listener.pid === selfPid || underPid(listener.pid, selfPid, byPid))
    return {
      port: listener.port,
      pid: listener.pid,
      ...(run ? { run: { id: run.id, projectId: run.projectId, name: run.name } } : {}),
      ...(https ? { https: true } : {}),
      name,
      command: proc?.command ?? '',
      startedAt: proc?.startedAt ?? null,
      host: listener.host,
      tabId,
      noise: own ? 'dawsha' : systemNoise(listener.port, proc?.name ?? '', listener.host)
    }
  })
}

/** The pids under `pid` in the process table, children before parents, for stopping a server and what it started. A row that started before its parent is a reused pid, not a child. */
export function descendantsOf(pid: number, processes: readonly ProcInfo[]): number[] {
  const byPid = new Map(processes.map(proc => [proc.pid, proc]))
  const children = new Map<number, ProcInfo[]>()
  for (const proc of processes) children.set(proc.ppid, [...(children.get(proc.ppid) ?? []), proc])
  const found: number[] = []
  const walk = (parent: number, depth: number): void => {
    if (depth > MAX_CHAIN) return
    const parentStart = byPid.get(parent)?.startedAt ?? null
    for (const proc of children.get(parent) ?? []) {
      const child = proc.pid
      if (child === parent || found.includes(child)) continue
      if (parentStart !== null && proc.startedAt !== null && proc.startedAt < parentStart - 1000) continue
      walk(child, depth + 1)
      found.push(child)
    }
  }
  walk(pid, 0)
  return found
}

const ESCAPE = /\u001b\[[0-9;?]*[ -/]*[@-~]|\u001b\][^\u0007]*(?:\u0007|\u001b\\)/g

const CLOCK = /\b\d{1,2}:\d{2}:\d{2}(?:[.,]\d+)?\b/g

/** The port a program says is already taken ("EADDRINUSE ...:5173", "Port 5173 is already in use", "address already in use :::8080"), or null. Clock times are ignored. */
export function portInUse(output: string): number | null {
  const text = output.replace(ESCAPE, '').replace(CLOCK, ' ')
  let found: string | undefined = /port\s+(\d{2,5})\s+is\s+(?:already\s+)?(?:in use|taken|busy)/i.exec(text)?.[1]
  if (found === undefined) {
    const line = text.split(/\r?\n/).find(item => /EADDRINUSE|address already in use|(?:listen|bind)\b.*\balready/i.test(item))
    if (line) found = /(?:EADDRINUSE|address already in use|\bin use)\b[^\n]*?:(\d{2,5})(?!\d)/i.exec(line)?.[1] ?? [...line.matchAll(/:(\d{2,5})(?!\d)/g)].pop()?.[1]
  }
  const port = Number(found)
  return Number.isInteger(port) && port >= 1 && port <= 65535 ? port : null
}

export interface PortWish {
  tabId: string
  port: number
  at: number
}

/** How long a "port in use" message counts as a conflict while the port stays held. */
export const CONFLICT_WINDOW_MS = 10 * 60_000

/** The wishes that still hold: the port is listed, another tab's process (or none of Dawsha's) holds it, and the message is recent. */
export function conflictsOf(wishes: readonly PortWish[], ports: readonly DevPort[], now: number): PortConflict[] {
  const found: PortConflict[] = []
  for (const wish of wishes) {
    if (now - wish.at > CONFLICT_WINDOW_MS) continue
    const holder = ports.find(port => port.port === wish.port && port.tabId !== wish.tabId)
    const own = ports.some(port => port.port === wish.port && port.tabId === wish.tabId)
    if (!holder || own || found.some(item => item.port === wish.port && item.tabId === wish.tabId)) continue
    found.push({ port: wish.port, tabId: wish.tabId, holderPid: holder.pid })
  }
  return found
}

/** "1h 12m", "3d 4h", "45s": the two largest units of an uptime. */
export function formatUptime(ms: number): string {
  const seconds = Math.max(0, Math.floor(ms / 1000))
  if (seconds < 60) return `${seconds}s`
  const minutes = Math.floor(seconds / 60)
  if (minutes < 60) return `${minutes}m`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) return `${hours}h ${minutes % 60}m`
  return `${Math.floor(hours / 24)}d ${hours % 24}h`
}

export const portUrl = (port: number | DevPort): string =>
  typeof port === 'number' ? `http://localhost:${port}` : `http${port.https ? 's' : ''}://localhost:${port.port}`

/** Ports the owner sees: everything, or without the noise unless they chose to see it. */
export const visiblePorts = (ports: readonly DevPort[], showAll: boolean): DevPort[] =>
  showAll ? [...ports] : ports.filter(port => port.noise === null ||
    (port.run && port.port > LAST_REGISTERED_PORT && port.host !== 'other'))

/** True when the views may offer Stop: not a system service and not Dawsha's own process. */
export const canOfferStop = (port: Pick<DevPort, 'pid' | 'noise'>): boolean => port.noise !== 'dawsha' && port.noise !== 'system' && port.pid > 4

/** Processes Dawsha never stops: itself and everything above it (protectedPids), the system, and noise rows. */
export function stoppable(port: DevPort, selfPid: number, protectedPids: readonly number[]): boolean {
  return canOfferStop(port) && port.pid !== selfPid && !protectedPids.includes(port.pid)
}

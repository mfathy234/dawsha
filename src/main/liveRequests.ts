import { app } from 'electron'
import { spawn } from 'node:child_process'
import { existsSync } from 'node:fs'
import { createInterface } from 'node:readline'
import { isAbsolute, join } from 'node:path'
import { resolveExecutable, platformExecutableDirs } from './executables'
import { devPorts } from './devPortsService'

export function requestLine(line: string, port: number): string | null {
  try {
    const data = JSON.parse(line)
    if (Number(data.port) !== port || !/^\d{2}:\d{2}:\d{2}\.\d{3}$/.test(data.time) ||
        typeof data.request !== 'string' || !/^[A-Z-]+ \/[^\r\n]*$/.test(data.request) || !/^[1-5]\d\d$/.test(data.status)) return null
    const severity = data.status >= 500 ? 'ERROR' : data.status >= 400 ? 'WARN' : 'INFO'
    return `${data.time} ${severity} ${data.request.split('?')[0].slice(0, 1050)}  ${data.status}`
  } catch { return null }
}

/** One reader per main window. The lease also cleans up after reloads or an unresponsive renderer. */
export function liveRequests() {
  let generation = 0
  let reader: ReturnType<typeof launch> | undefined
  let lease: ReturnType<typeof setTimeout> | undefined

  function stop() {
    generation++
    clearTimeout(lease)
    reader?.close()
    reader = undefined
  }

  function launch(pid: number, port: number, started: number) {
    const exe = resolveExecutable(process.platform === 'win32' ? 'dotnet.exe' : 'dotnet', platformExecutableDirs())
    const dir = app.isPackaged ? join(process.resourcesPath, 'request-feed')
      : join(__dirname, '..', '..', 'build', 'request-feed')
    const dll = join(dir, 'RequestFeed.dll')
    if (!exe || !isAbsolute(exe) || !existsSync(dll)) return
    const child = spawn(exe, [dll, String(pid), String(started)], { cwd: dir, windowsHide: true, stdio: ['pipe', 'pipe', 'ignore'] })
    const rows: string[] = []
    let active = false
    let closed = false
    child.stdin.on('error', () => {})
    child.on('error', () => { closed = true })
    child.once('close', () => { closed = true })
    createInterface({ input: child.stdout }).on('line', line => {
      if (line === 'ready') { active = true; return }
      const row = requestLine(line, port)
      if (row) {
        rows.push(row)
        if (rows.length > 400) rows.shift()
      }
    })
    return {
      pid, port, started,
      read: () => ({ active: active && !closed, closed, output: rows.join('\n') }),
      close() {
        child.stdin.end()
        setTimeout(() => { if (!closed) child.kill() }, 2000).unref()
      }
    }
  }

  async function read(pid: number, port: number, started: number) {
    const unavailable = { active: false, closed: true, output: '' }
    if (![pid, port, started].every(Number.isSafeInteger) || pid <= 4 || port < 1 || port > 65535 || started <= 0) return unavailable
    if (!reader || reader.pid !== pid || reader.port !== port || reader.started !== started) {
      stop()
      const ticket = generation
      const state = await devPorts.read(true, true)
      const match = state.ok && state.ports.find(p => p.pid === pid && p.port === port && p.startedAt === started && !p.noise && !p.run && !p.tabId)
      if (!match || generation !== ticket || !isDotNetCommand(match.command)) return unavailable
      reader = launch(pid, port, started)
    }
    clearTimeout(lease)
    lease = setTimeout(stop, 15000)
    const snapshot = reader?.read() ?? unavailable
    // Deliver the disconnect once. The renderer stops polling until the user refreshes.
    if (snapshot.closed) stop()
    return snapshot
  }
  return { read, stop }
}

export function isDotNetCommand(command: string): boolean {
  return /[\\/]bin[\\/](?:Debug|Release)[\\/]net\d+\.\d+/i.test(command) ||
    /^(?:"[^"]*[\\/]|[^\s"]*[\\/])?dotnet(?:\.exe)?"?\s+/i.test(command)
}

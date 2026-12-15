import { execFile, spawn } from 'node:child_process'
import type { ServerTransport } from './host'
import type { ServerSpec } from './protocol'

const quote = (value: string): string => /[\s"&|<>^]/.test(value) ? `"${value.replace(/"/g, '\\"')}"` : value

function killTree(pid: number | undefined): void {
  if (!pid) return
  if (process.platform === 'win32') {
    execFile('taskkill', ['/PID', String(pid), '/T', '/F'], { windowsHide: true, timeout: 3000 }, () => undefined)
    return
  }
  try { process.kill(-pid, 'SIGKILL') } catch { try { process.kill(pid, 'SIGKILL') } catch { /* already gone */ } }
}

/** Starts a language server as a child process of the host and exposes its stdio as the JSON-RPC transport. */
export function launchServer(spec: ServerSpec): ServerTransport {
  const env = { ...process.env, ...spec.env }
  const shim = process.platform === 'win32' && /\.(cmd|bat)$/i.test(spec.command)
  const child = shim
    ? spawn(quote(spec.command), spec.args.map(quote), { cwd: spec.cwd, shell: true, windowsHide: true, stdio: 'pipe', env })
    : spawn(spec.command, spec.args, { cwd: spec.cwd, shell: false, windowsHide: true, detached: process.platform !== 'win32', stdio: 'pipe', env })
  let stderr = ''
  child.stderr.on('data', (chunk: Buffer) => { stderr = (stderr + chunk.toString('utf8')).slice(-4096) })
  return {
    ...(child.pid ? { pid: child.pid } : {}),
    input: child.stdout,
    output: child.stdin,
    kill: () => new Promise<void>((resolve) => {
      if (child.exitCode !== null || child.signalCode !== null) return resolve()
      const timer = setTimeout(resolve, 3000)
      timer.unref?.()
      child.once('exit', () => { clearTimeout(timer); resolve() })
      killTree(child.pid)
    }),
    onExit: (listener) => {
      child.once('exit', (code) => listener(code, stderr))
      child.once('error', (error) => listener(null, error.message))
    }
  }
}

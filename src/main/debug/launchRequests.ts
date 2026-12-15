import { createServer } from 'node:net'
import { resolvePython } from '../pythonCommand'
import { dirname, join, posix } from 'node:path'
import type { ExceptionFilter, SourceBreakpoint, ToolchainId } from '../../shared/debug'
import { platformExecutableDirs, resolveExecutable } from '../executables'
import type { Toolchain } from '../toolchain'
import type { ResolvedConfig } from './configs'
import { splitCommandLine } from './configs'
import type { AdapterSpec, DebugLaunchRequest } from './types'

export function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = createServer()
    server.once('error', reject)
    server.listen(0, '127.0.0.1', () => {
      const address = server.address()
      server.close(() => (address && typeof address === 'object' ? resolve(address.port) : reject(new Error('No free port.'))))
    })
  })
}

export interface LaunchInput {
  config: ResolvedConfig
  root: string
  cwd: string
  appId: string
  env: Record<string, string>
  /** The built assembly of a .NET project. */
  dll?: string
  extraArgs: string
  breakpoints: Record<string, SourceBreakpoint[]>
  exceptions: ExceptionFilter[]
  toolchain: Toolchain
  fakeAdapter: string | null
}

export type LaunchResult = { ok: true; request: DebugLaunchRequest } | { ok: false; missing: ToolchainId } | { ok: false; error: string }

const asNode = (env: Record<string, string> = {}): Record<string, string> => ({ ...env, ELECTRON_RUN_AS_NODE: '1' })

/** The adapter and DAP launch arguments for a configuration; a missing toolchain is reported by id so the UI can offer the download. */
export async function buildLaunchRequest(input: LaunchInput): Promise<LaunchResult> {
  const { config, root, cwd, toolchain } = input
  const base = { folder: input.root, appId: input.appId, name: config.name, root, breakpoints: input.breakpoints, exceptions: input.exceptions } as const
  const typed = splitCommandLine(input.extraArgs)
  const appArgs = config.kind === 'net' ? config.appArgs : config.script ? typed.slice(2) : typed

  if (input.fakeAdapter) {
    return { ok: true, request: { ...base, family: 'fake', adapter: { transport: 'stdio', command: process.execPath, args: [input.fakeAdapter], env: asNode() }, request: 'launch', args: { program: input.dll ?? join(root, config.project ?? config.source), cwd, env: input.env, args: appArgs } } }
  }

  if (config.kind === 'net') {
    if (!input.dll) return { ok: false, error: 'The project has not been built.' }
    const preferred = await toolchain.dotnetDebugger()
    const order: ToolchainId[] = preferred === 'sharpdbg' ? ['sharpdbg', 'netcoredbg'] : ['netcoredbg', 'sharpdbg']
    for (const id of order) {
      const place = await toolchain.location(id)
      if (!place) continue
      const dotnet = resolveExecutable('dotnet', platformExecutableDirs()) ?? 'dotnet'
      const adapter: AdapterSpec = id === 'sharpdbg'
        ? { transport: 'stdio', command: dotnet, args: [place.entry, '--interpreter=vscode'], cwd }
        : { transport: 'stdio', command: place.entry, args: ['--interpreter=vscode'], cwd }
      return { ok: true, request: { ...base, family: 'dotnet', adapter, request: 'launch', args: { program: input.dll, args: appArgs, cwd, env: input.env, stopAtEntry: false, console: 'internalConsole', justMyCode: true } } }
    }
    return { ok: false, missing: preferred }
  }

  if (config.kind === 'node') {
    const place = await toolchain.location('js-debug')
    if (!place) return { ok: false, missing: 'js-debug' }
    const node = resolveExecutable('node', platformExecutableDirs())
    const port = await freePort()
    const adapter: AdapterSpec = { transport: 'tcp', command: node ?? process.execPath, args: [place.entry, String(port), '127.0.0.1'], host: '127.0.0.1', port, cwd, ...(node ? {} : { env: asNode() }) }
    if (config.testLaunch) {
      const args = { type: 'pwa-node', name: config.name, cwd, env: input.env, console: 'internalConsole', autoAttachChildProcesses: true, skipFiles: ['<node_internals>/**'], program: join(root, config.testLaunch.program), args: config.testLaunch.args }
      return { ok: true, request: { ...base, family: 'node', adapter, request: 'launch', args } }
    }
    const script = config.script ? { runtimeExecutable: config.manager ?? 'npm', runtimeArgs: ['run', config.script, ...(appArgs.length ? ['--', ...appArgs] : [])] } : { program: join(root, config.source) }
    return { ok: true, request: { ...base, family: 'node', adapter, request: 'launch', args: { type: 'pwa-node', name: config.name, cwd, env: input.env, console: 'internalConsole', autoAttachChildProcesses: true, skipFiles: ['<node_internals>/**'], ...script } } }
  }

  if (config.kind === 'python') {
    const place = await toolchain.location('debugpy')
    if (!place) return { ok: false, missing: 'debugpy' }
    const interpreter = await resolvePython()
    const python = resolveExecutable(interpreter, platformExecutableDirs()) ?? interpreter
    const adapter: AdapterSpec = { transport: 'stdio', command: python, args: ['-m', 'debugpy.adapter'], cwd, env: { PYTHONPATH: dirname(dirname(place.entry)) } }
    const program = config.pyFile ?? splitCommandLine(config.args)[0] ?? ''
    return { ok: true, request: { ...base, family: 'python', adapter, request: 'launch', args: { type: 'python', name: config.name, program: join(root, program), args: splitCommandLine(config.args).slice(1), cwd, env: input.env, console: 'internalConsole', justMyCode: true, python: python } } }
  }

  return { ok: false, error: 'This configuration cannot be debugged.' }
}

export const dllDirectory = (project: string): string => posix.dirname(project)

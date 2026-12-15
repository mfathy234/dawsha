import { readdir, readFile, realpath, stat } from 'node:fs/promises'
import { homedir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { resolveExecutable } from '../executables'
import type { NavigationProcesses } from './processes'
import { containsProjectPath as inside } from '../projectContainment'

async function safeText(root: string, file: string): Promise<string> {
  try {
    const full = await realpath(file)
    if (!inside(root, full) || (await stat(full)).size > 1024 * 1024) return ''
    return await readFile(full, 'utf8')
  } catch { return '' }
}

export async function findSolution(folder: string, file: string): Promise<string | null> {
  const root = await realpath(folder)
  let directory = dirname(await realpath(file))
  let project: string | null = null
  while (inside(root, directory)) {
    const entries = await readdir(directory).catch((): string[] => [])
    if (!project) project = entries.filter(name => /\.csproj$/i.test(name)).sort().map(name => join(directory, name))[0] ?? null
    const solutions: string[] = []
    for (const name of entries.filter(name => /\.sln$/i.test(name)).sort()) {
      const actual = await realpath(join(directory, name)).catch(() => null)
      if (actual && inside(root, actual)) solutions.push(name)
    }
    if (solutions.length === 1) return join(directory, solutions[0])
    for (const name of solutions) {
      const solution = join(directory, name)
      const text = await safeText(root, solution)
      const projects = [...text.matchAll(/"([^"\r\n]+\.csproj)"/gi)].map(match => resolve(directory, match[1].replace(/\\/g, '/')))
      if (project && projects.some(candidate => candidate.toLowerCase() === project!.toLowerCase())) return solution
    }
    if (directory === root) break
    directory = dirname(directory)
  }
  return null
}

export function executable(name: string): string | null {
  const command = process.platform === 'win32' ? `${name}.exe` : name
  return resolveExecutable(command, [join(homedir(), '.dotnet', 'tools')])
}

export type InstallResult = { ok: true } | { ok: false; error: string }

/** Finds and installs the C# language server. The server itself runs in the language host. */
export const CSHARP_LS_VERSION = '0.20.0'

export class CsharpTooling {
  private sdk: Promise<boolean> | undefined
  private installing: Promise<InstallResult> | undefined

  constructor(private readonly processes: Pick<NavigationProcesses, 'run'>, readonly findExecutable = executable) {}

  canInstall(): Promise<boolean> {
    if (this.sdk) return this.sdk
    const dotnet = this.findExecutable('dotnet')
    this.sdk = dotnet ? this.processes.run(dotnet, ['--list-sdks']).then(result => result.ok && /\d+\.\d+\.\d+\s+\[/.test(result.stdout)) : Promise.resolve(false)
    return this.sdk
  }

  install(): Promise<InstallResult> {
    if (!this.installing) this.installing = this.installTool().finally(() => { this.installing = undefined })
    return this.installing
  }

  private async installTool(): Promise<InstallResult> {
    const dotnet = this.findExecutable('dotnet')
    if (!dotnet || !(await this.canInstall())) return { ok: false, error: 'Install a dotnet SDK before installing csharp-ls.' }
    try {
      const result = await this.processes.run(dotnet, ['tool', 'install', '-g', 'csharp-ls', '--version', CSHARP_LS_VERSION], 120_000)
      return result.ok ? { ok: true } : { ok: false, error: `Could not install csharp-ls: ${result.error}` }
    } catch (error) { return { ok: false, error: `Could not install csharp-ls: ${error instanceof Error ? error.message : 'the install did not start'}` } }
  }
}

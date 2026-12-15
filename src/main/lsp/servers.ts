import { existsSync } from 'node:fs'
import { readFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { pathToFileURL } from 'node:url'
import type { LspLanguage } from '../../shared/lsp'
import { findSolution } from '../codeNav/csharp'
import { resolveExecutable } from '../executables'
import type { ServerSpec } from './protocol'

export type Detection =
  | { ok: true; spec: ServerSpec }
  | { ok: false; language: LspLanguage; canInstall: boolean; message: string }

export interface DetectDeps {
  findExecutable(name: string): string | null
  canInstallCsharp(): Promise<boolean>
  /** Paths of the bundled language server and TypeScript. */
  bundled(): { cli: string; tsserver: string }
  exists(path: string): boolean
  workspaceTypescript(folder: string): Promise<boolean>
  solution(folder: string, file: string): Promise<string | null>
  nodeCommand(): { command: string; env: Record<string, string> }
}

function unpacked(path: string): string { return path.replace(/app\.asar([\\/])/, 'app.asar.unpacked$1') }

export function bundledTypescript(): { cli: string; tsserver: string } {
  return {
    cli: unpacked(require.resolve('typescript-language-server/lib/cli.mjs')),
    tsserver: unpacked(require.resolve('typescript/lib/tsserver.js'))
  }
}

/** The app's own Electron binary runs the server as plain Node; a development run uses the Node that started it. */
export function nodeCommand(): { command: string; env: Record<string, string> } {
  return { command: process.execPath, env: process.versions.electron ? { ELECTRON_RUN_AS_NODE: '1' } : {} }
}

/** A project opts in to its own TypeScript with `{ "typescript": "workspace" }` in `.dawsha/lsp.json`. */
async function readWorkspaceChoice(folder: string): Promise<boolean> {
  try {
    const parsed: unknown = JSON.parse(await readFile(join(folder, '.dawsha', 'lsp.json'), 'utf8'))
    return (parsed as { typescript?: unknown } | null)?.typescript === 'workspace'
  } catch { return false }
}

export function defaultDeps(canInstallCsharp: () => Promise<boolean>, findExecutable: (name: string) => string | null): DetectDeps {
  return { findExecutable, canInstallCsharp, bundled: bundledTypescript, exists: existsSync, workspaceTypescript: readWorkspaceChoice, solution: findSolution, nodeCommand }
}

export const executableOnPath = (name: string, extraDirs: string[] = []): string | null => resolveExecutable(process.platform === 'win32' ? `${name}.exe` : name, extraDirs) ?? (process.platform === 'win32' ? resolveExecutable(`${name}.cmd`, extraDirs) : null)

async function typescript(folder: string, deps: DetectDeps): Promise<Detection> {
  const bundled = deps.bundled()
  const own = join(folder, 'node_modules', 'typescript', 'lib', 'tsserver.js')
  const useOwn = await deps.workspaceTypescript(folder) && deps.exists(own)
  const node = deps.nodeCommand()
  return {
    ok: true,
    spec: {
      id: `typescript:${folder}`, language: 'typescript', label: 'typescript-language-server',
      command: node.command, args: [bundled.cli, '--stdio'], cwd: folder, env: node.env, rootPath: folder,
      reportsLoad: true,
      initializationOptions: { hostInfo: 'dawsha', tsserver: { path: useOwn ? own : bundled.tsserver }, preferences: { includePackageJsonAutoImports: 'off' } }
    }
  }
}

async function csharp(folder: string, file: string, deps: DetectDeps): Promise<Detection> {
  const exe = (name: string): string | null => deps.findExecutable(name)
  const solution = await deps.solution(folder, file).catch(() => null)
  const root = solution ? dirname(solution) : folder
  const id = `csharp:${solution ?? folder}`
  const csharpLs = exe('csharp-ls')
  if (csharpLs) return { ok: true, spec: { id, language: 'csharp', label: 'csharp-ls', command: csharpLs, args: solution ? ['--solution', solution] : [], cwd: root, rootPath: folder, reportsLoad: true, reopenAfterLoad: true } }
  const roslyn = exe('Microsoft.CodeAnalysis.LanguageServer')
  if (roslyn) {
    return {
      ok: true,
      spec: {
        id, language: 'csharp', label: 'Roslyn language server', command: roslyn, args: ['--stdio', '--logLevel', 'Warning', '--extensionLogDirectory', join(root, '.dawsha', 'logs')],
        cwd: root, rootPath: folder, reportsLoad: true, reopenAfterLoad: true, afterInitialize: solution ? [{ method: 'solution/open', params: { solution: pathToFileURL(solution).href } }] : [{ method: 'project/open', params: { projects: [] } }]
      }
    }
  }
  const omnisharp = exe('OmniSharp') ?? exe('omnisharp')
  if (omnisharp) return { ok: true, spec: { id, language: 'csharp', label: 'OmniSharp', command: omnisharp, args: ['--languageserver', ...(solution ? ['-s', solution] : [])], cwd: root, rootPath: folder, reopenAfterLoad: true } }
  return { ok: false, language: 'csharp', canInstall: await deps.canInstallCsharp(), message: 'No C# language server found.' }
}

function python(folder: string, deps: DetectDeps): Detection {
  for (const name of ['pyright-langserver', 'basedpyright-langserver']) {
    const command = deps.findExecutable(name)
    if (command) return { ok: true, spec: { id: `python:${folder}`, language: 'python', label: name.replace('-langserver', ''), command, args: ['--stdio'], cwd: folder, rootPath: folder } }
  }
  return { ok: false, language: 'python', canInstall: false, message: 'No Python language server found.' }
}

export async function detectServer(language: LspLanguage, folder: string, file: string, deps: DetectDeps): Promise<Detection> {
  switch (language) {
    case 'typescript': return typescript(folder, deps)
    case 'csharp': return csharp(folder, file, deps)
    case 'python': return python(folder, deps)
  }
}

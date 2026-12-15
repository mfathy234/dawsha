import { createHash } from 'node:crypto'
import { existsSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { pathToFileURL } from 'node:url'
import type { LspLanguage } from '../../shared/lsp'
import { findSolution } from '../codeNav/csharp'
import { resolveExecutable } from '../executables'
import type { ServerSpec } from './protocol'
import { tsserverOf, type WorkspaceTypescript } from './workspaceTypescript'

export type Detection =
  | { ok: true; spec: ServerSpec }
  | { ok: false; language: LspLanguage; canInstall: boolean; message: string }

export interface DetectDeps {
  findExecutable(name: string): string | null
  canInstallCsharp(): Promise<boolean>
  /** Paths of the bundled language server and TypeScript. */
  bundled(): { cli: string; tsserver: string }
  exists(path: string): boolean
  /** Whether the person approved this project's own tsserver (the path given) in the app's settings. */
  workspaceTypescript(folder: string, tsserver: string): Promise<boolean>
  solution(folder: string, file: string): Promise<string | null>
  nodeCommand(): { command: string; env: Record<string, string> }
  /** Where a server writes its logs for a project: the app's data folder, never the repository. */
  logDirectory(root: string): string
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

export function defaultDeps(canInstallCsharp: () => Promise<boolean>, findExecutable: (name: string) => string | null, workspace: Pick<WorkspaceTypescript, 'approved'>, logsRoot: string): DetectDeps {
  return { findExecutable, canInstallCsharp, bundled: bundledTypescript, exists: existsSync, workspaceTypescript: async (folder, tsserver) => workspace.approved(folder, tsserver), solution: findSolution, nodeCommand, logDirectory: (root) => join(logsRoot, createHash('sha1').update(root).digest('hex').slice(0, 12)) }
}

export const executableOnPath = (name: string, extraDirs: string[] = []): string | null => resolveExecutable(process.platform === 'win32' ? `${name}.exe` : name, extraDirs) ?? (process.platform === 'win32' ? resolveExecutable(`${name}.cmd`, extraDirs) : null)

async function typescript(folder: string, deps: DetectDeps): Promise<Detection> {
  const bundled = deps.bundled()
  const own = tsserverOf(folder)
  const useOwn = deps.exists(own) && await deps.workspaceTypescript(folder, own)
  const node = deps.nodeCommand()
  return {
    ok: true,
    spec: {
      id: `typescript:${folder}`, language: 'typescript', label: 'typescript-language-server',
      command: node.command, args: [bundled.cli, '--stdio'], cwd: folder, env: node.env, rootPath: folder,
      reportsLoad: true,
      initializationOptions: { hostInfo: 'dawsha', tsserver: { path: useOwn ? own : bundled.tsserver }, preferences: { includePackageJsonAutoImports: 'off', providePrefixAndSuffixTextForRename: false } }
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
        id, language: 'csharp', label: 'Roslyn language server', command: roslyn, args: ['--stdio', '--logLevel', 'Warning', '--extensionLogDirectory', deps.logDirectory(root)],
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

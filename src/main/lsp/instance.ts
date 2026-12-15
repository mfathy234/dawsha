import { realpath } from 'node:fs/promises'
import { homedir } from 'node:os'
import { join, relative } from 'node:path'
import { app, utilityProcess } from 'electron'
import type { LspDiagnosticsEvent, LspStateEvent } from '../../shared/lsp'
import { CsharpTooling } from '../codeNav/csharp'
import { NavigationProcesses } from '../codeNav/processes'
import { canonicalPath } from '../canonicalPath'
import { platformExecutableDirs } from '../executables'
import { repoRoot } from '../gitCommit'
import { readProjectFile, resolveProjectFile } from '../gitWorkspace'
import { createLspHostClient, type HostProcess } from './hostClient'
import type { HostMessage } from './protocol'
import { defaultDeps, detectServer, executableOnPath } from './servers'
import { createLspService } from './service'
import { createWorkspaceTypescript } from './workspaceTypescript'

interface Sink { diagnostics(event: LspDiagnosticsEvent): void; state(event: LspStateEvent): void }
let sink: Sink = { diagnostics: () => undefined, state: () => undefined }

/** The window that receives diagnostics and server states; set once by the IPC registration. */
export function setLspSink(next: Sink): void { sink = next }

function forkHost(): HostProcess {
  const child = utilityProcess.fork(join(__dirname, 'lspHost.js'), [], { serviceName: 'Dawsha Language', stdio: 'ignore' })
  return {
    postMessage: (message) => child.postMessage(message),
    onMessage: (listener) => { child.on('message', (message: HostMessage) => listener(message)) },
    onExit: (listener) => { child.once('exit', listener); child.once('error', listener) },
    kill: () => { child.kill() }
  }
}

export const navigationProcesses = new NavigationProcesses()
const extraDirs = [join(homedir(), '.dotnet', 'tools'), ...platformExecutableDirs()]
const findExecutable = (name: string): string | null => executableOnPath(name, extraDirs)
export const csharpTooling = new CsharpTooling(navigationProcesses, findExecutable)
export const workspaceTypescript = createWorkspaceTypescript(join(app.getPath('userData'), 'lsp-workspace-typescript.json'))
const deps = defaultDeps(() => csharpTooling.canInstall(), findExecutable, workspaceTypescript, join(app.getPath('userData'), 'lsp-logs'))

export async function relativeToProject(folder: string, full: string): Promise<string | null> {
  const root = await realpath(await repoRoot(folder) ?? folder).catch(() => null)
  if (!root) return null
  const rel = relative(root, await canonicalPath(full)).replace(/\\/g, '/')
  return rel === '' || rel.startsWith('..') || /^[A-Za-z]:/.test(rel) ? null : rel
}

export const lspService = createLspService({
  host: createLspHostClient(forkHost),
  detect: (language, folder, file) => detectServer(language, folder, file, deps),
  async resolveFile(folder, path) {
    const target = await resolveProjectFile(folder, path)
    return target.ok ? { ok: true, full: target.full, rel: target.realRel } : { ok: false, error: target.error }
  },
  async readText(folder, rel) {
    const read = await readProjectFile(folder, rel)
    return read.ok ? read.text : null
  },
  relative: relativeToProject,
  installCsharp: () => csharpTooling.install(),
  emitDiagnostics: (event) => sink.diagnostics(event),
  emitState: (event) => sink.state(event)
})


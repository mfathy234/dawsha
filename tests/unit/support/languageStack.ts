import { tmpdir } from 'node:os'
import { realpath } from 'node:fs/promises'
import { relative } from 'node:path'
import type { LspDiagnosticsEvent, LspStateEvent } from '../../../src/shared/lsp'
import { LspNavClient } from '../../../src/main/codeNav/lspNav'
import { canonicalPath } from '../../../src/main/canonicalPath'
import { repoRoot } from '../../../src/main/gitCommit'
import { readProjectFile, resolveProjectFile } from '../../../src/main/gitWorkspace'
import { createLspHost, type Launch } from '../../../src/main/lsp/host'
import type { HostClient } from '../../../src/main/lsp/hostClient'
import { launchServer } from '../../../src/main/lsp/launch'
import type { HostEvent, HostMessage, HostReply, ServerSpec } from '../../../src/main/lsp/protocol'
import { defaultDeps, detectServer, type Detection } from '../../../src/main/lsp/servers'
import { createLspService } from '../../../src/main/lsp/service'

/** The language host and service wired together in one process, with a real or scripted server behind them. */
export function languageStack(options: { launch?: Launch; detect?: (language: string, folder: string, file: string) => Promise<Detection>; idleMs?: number } = {}) {
  const listeners = new Set<(event: HostEvent) => void>()
  const host = createLspHost({
    launch: options.launch ?? launchServer,
    idleMs: options.idleMs,
    emit: (message: HostMessage) => { for (const listener of listeners) listener(message as HostEvent) }
  })
  let nextId = 1
  const client: HostClient = {
    call: (request) => host.handle({ ...request, id: nextId++ } as never),
    start(request) {
      const id = nextId++
      return { id, reply: host.handle({ ...request, id } as never) as Promise<HostReply> }
    },
    post(request) { void host.handle({ ...request, id: nextId++ } as never) },
    onEvent(listener) { listeners.add(listener); return () => { listeners.delete(listener) } },
    dispose() { void host.dispose() }
  }
  const diagnostics: LspDiagnosticsEvent[] = []
  const states: LspStateEvent[] = []
  const deps = defaultDeps(async () => false, () => null, { approved: () => false }, tmpdir())
  const relativeToProject = async (folder: string, full: string): Promise<string | null> => {
    const root = await realpath(await repoRoot(folder) ?? folder)
    const rel = relative(root, await canonicalPath(full)).replace(/\\/g, '/')
    return rel === '' || rel.startsWith('..') ? null : rel
  }
  const service = createLspService({
    host: client,
    detect: (language, folder, file) => options.detect ? options.detect(language, folder, file) : detectServer(language, folder, file, deps),
    async resolveFile(folder, path) {
      const target = await resolveProjectFile(folder, path)
      return target.ok ? { ok: true, full: target.full, rel: target.realRel } : { ok: false, error: target.error }
    },
    async readText(folder, rel) {
      const read = await readProjectFile(folder, rel)
      return read.ok ? read.text : null
    },
    relative: relativeToProject,
    installCsharp: async () => ({ ok: false, error: 'not available in tests' }),
    emitDiagnostics: (event) => { diagnostics.push(event) },
    emitState: (event) => { states.push(event) }
  })
  return {
    service,
    host,
    diagnostics,
    states,
    nav: (folder: string, language: 'typescript' | 'csharp' | 'python') => new LspNavClient(service, folder, language, (file) => relativeToProject(folder, file)),
    dispose: async (): Promise<void> => { service.dispose(); await host.dispose() }
  }
}

export const specFor = (id: string, language: ServerSpec['language'], folder: string): ServerSpec => ({ id, language, label: 'scripted', command: 'scripted', args: [], cwd: folder, rootPath: folder })

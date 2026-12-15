import { csharpTooling, lspService, navigationProcesses } from '../lsp/instance'
import { LspNavClient } from './lspNav'
import { CodeNavRouter } from './router'
import { relativeToProject } from '../lsp/instance'

export const codeNavigation = new CodeNavRouter({
  typescript: async folder => {
    const client = new LspNavClient(lspService, folder, 'typescript', file => relativeToProject(folder, file))
    return client
  },
  csharp: async (folder, file) => {
    const rel = await relativeToProject(folder, file)
    if (!rel) return null
    const state = await lspService.ensure(folder, rel)
    return state?.state === 'missing' ? null : new LspNavClient(lspService, folder, 'csharp', path => relativeToProject(folder, path))
  },
  canInstall: () => csharpTooling.canInstall()
})

export async function installCodeNav(): Promise<{ ok: true } | { ok: false; error: string }> {
  const result = await lspService.install()
  if (result.ok) codeNavigation.installed()
  return result
}

export function stopCodeNavigation(): void { codeNavigation.stop(); lspService.dispose(); navigationProcesses.stop() }

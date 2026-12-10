import { app, dialog, safeStorage, type BrowserWindow } from 'electron'
import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { HttpStorage } from './storage'
import { HttpService } from './service'
import { registerHttpIpc } from './ipc'
import { HttpMcpAttachments } from './mcpAttach'
import { migrateLegacyHttpMcp } from './mcpMigration'
import type { SettingsStore } from '../settingsStore'

export function installHttp(getWindow: () => BrowserWindow | null, settings: SettingsStore, appData: string): { service: HttpService; mcp: HttpMcpAttachments; stop(): Promise<void> } {
  const cipher = {
    encryptString(value: string): Buffer {
      if (!safeStorage.isEncryptionAvailable() || process.platform === 'linux' && safeStorage.getSelectedStorageBackend() === 'basic_text') throw new Error('Secure OS credential storage is unavailable; HTTP secrets cannot be saved')
      return safeStorage.encryptString(value)
    },
    decryptString(value: Buffer): string { return safeStorage.decryptString(value) }
  }
  const offscreen = process.env.DAWSHA_OFFSCREEN === '1'
  const mcp = new HttpMcpAttachments({
    dir: join(appData, 'http-mcp'),
    enabled: () => settings.get().http.agentAccess !== 'off',
    entrypoint: () => {
      const cliFile = app.isPackaged ? join(process.resourcesPath, 'dawsha-cli.cjs') : join(app.getAppPath(), 'build', 'dawsha-cli.cjs')
      return existsSync(cliFile) ? { command: process.execPath, cliFile } : null
    }
  })
  mcp.clear()
  const migration = offscreen ? Promise.resolve() : migrateLegacyHttpMcp(join(appData, 'http-mcp-migrated'))
  const service = new HttpService({
    storage: new HttpStorage(appData, cipher),
    settings: () => settings.get().http,
    saveSettings: async http => { settings.update({ http }) },
    trustCollection: async collection => {
      const options = { type: 'question' as const, title: 'Trust collection scripts', message: `Allow scripts in “${collection.name}” to run?`, detail: 'Scripts can send requests and use this workspace’s variables. Trust is saved on this machine only.', buttons: ['Skip scripts', 'Trust collection'], defaultId: 0, cancelId: 0, noLink: true }
      const window = getWindow(); const result = window ? await dialog.showMessageBox(window, options) : await dialog.showMessageBox(options)
      return result.response === 1
    },
    chooseSavePath: async (purpose, suggestedName) => {
      const filters = purpose === 'run-results' ? [{ name: 'JSON', extensions: ['json'] }] : [{ name: 'All files', extensions: ['*'] }]
      const options = { title: purpose === 'run-results' ? 'Export run results' : 'Save response body', defaultPath: suggestedName, filters }
      const window = getWindow(); const result = window ? await dialog.showSaveDialog(window, options) : await dialog.showSaveDialog(options)
      return result.canceled ? null : result.filePath ?? null
    },
    pickFile: async purpose => {
      if (purpose === 'export') return (await dialog.showSaveDialog({ title: 'Export HTTP collection', defaultPath: 'collection.postman_collection.json' })).filePath ?? null
      const result = await dialog.showOpenDialog({ title: purpose === 'import' ? 'Import HTTP requests' : purpose === 'data' ? 'Choose runner data' : 'Choose request body', properties: ['openFile'] })
      return result.canceled ? null : result.filePaths[0] ?? null
    }
  })
  const stopIpc = registerHttpIpc(getWindow, service)
  const stopSettings = settings.onChange(() => {
    if (settings.get().http.agentAccess !== 'off') return
    mcp.clear()
    for (const approval of service.approvalManager.list()) void service.answerApproval(approval.id, 'deny')
  })
  return { service, mcp, stop: async () => { stopIpc(); stopSettings(); await service.close(); await migration.catch(() => undefined); mcp.clear() } }
}

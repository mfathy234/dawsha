import { app, dialog, safeStorage, type BrowserWindow } from 'electron'
import { join } from 'node:path'
import { HttpStorage } from './storage'
import { HttpService } from './service'
import { registerHttpIpc } from './ipc'
import { syncHttpMcp } from './mcpRegistration'
import type { SettingsStore } from '../settingsStore'

export function installHttp(getWindow: () => BrowserWindow | null, settings: SettingsStore, appData: string): { service: HttpService; stop(): Promise<void> } {
  const cipher = {
    encryptString(value: string): Buffer {
      if (!safeStorage.isEncryptionAvailable() || process.platform === 'linux' && safeStorage.getSelectedStorageBackend() === 'basic_text') throw new Error('Secure OS credential storage is unavailable; HTTP secrets cannot be saved')
      return safeStorage.encryptString(value)
    },
    decryptString(value: Buffer): string { return safeStorage.decryptString(value) }
  }
  let sync = Promise.resolve()
  let enabled: boolean | undefined
  const synchronize = (): void => {
    const next = settings.get().http.agentAccess !== 'off'
    if (next === enabled) return
    enabled = next
    // Automated/offscreen runs must not edit the person's agent configuration.
    if (process.env.DAWSHA_OFFSCREEN === '1') return
    sync = sync.catch(() => undefined).then(async () => {
      const result = await syncHttpMcp(next, { command: process.execPath, cliFile: app.isPackaged ? join(process.resourcesPath, 'dawsha-cli.cjs') : join(app.getAppPath(), 'build', 'dawsha-cli.cjs') })
      if (!result.ok) { enabled = undefined; console.warn('HTTP MCP configuration could not be updated:', result.error) }
    })
  }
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
    synchronize()
    if (settings.get().http.agentAccess === 'off') for (const approval of service.approvalManager.list()) void service.answerApproval(approval.id, 'deny')
  })
  synchronize()
  return { service, stop: async () => { stopIpc(); stopSettings(); await service.close(); await sync.catch(() => undefined) } }
}

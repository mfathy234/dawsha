import { app, ipcMain, shell } from 'electron'
import { IPC } from '../shared/ipc'
import type { AgentRule, AgentRulesInfo } from '../shared/agentRules/types'
import { configurePermissionDetection } from '../shared/permissionPrompt'
import { ensureAgentRulesFile, inspectAgentRules, reloadAgentRules } from './agentRules'
import type { SettingsStore } from './settingsStore'

export function registerAgentRules(settings: SettingsStore): void {
  const userData = (): string => app.getPath('userData')
  ipcMain.handle(IPC.agentRulesInfo, (): AgentRulesInfo => inspectAgentRules(userData()))
  ipcMain.handle(IPC.agentRulesOpen, async (): Promise<string | null> => {
    const error = await shell.openPath(ensureAgentRulesFile(userData()))
    return error === '' ? null : error
  })
  ipcMain.handle(IPC.agentRulesReload, (): { info: AgentRulesInfo; rules: readonly AgentRule[] } => {
    const result = reloadAgentRules(userData())
    configurePermissionDetection({ enhanced: settings.get().agentStatus.enhancedDetection, overrides: result.rules })
    return result
  })
}

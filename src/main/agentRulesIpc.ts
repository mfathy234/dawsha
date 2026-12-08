import { app, ipcMain, shell } from 'electron'
import { IPC } from '../shared/ipc'
import type { AgentRule, AgentRulesInfo } from '../shared/agentRules/types'
import { configurePermissionDetection } from '../shared/permissionPrompt'
import { ensureAgentRulesFile, inspectAgentRules, reloadAgentRules } from './agentRules'
import type { SettingsStore } from './settingsStore'
import { installSkill, removeInstalledSkill, skillStatus, type SkillHomes } from './dawshaSkillFiles'

export function registerAgentRules(settings: SettingsStore, skillHomes: () => SkillHomes): void {
  const userData = (): string => app.getPath('userData')
  ipcMain.handle(IPC.agentSkillStatus, () => skillStatus(skillHomes()))
  ipcMain.handle(IPC.agentSkillInstall, () => installSkill(skillHomes()))
  ipcMain.handle(IPC.agentSkillRemove, () => removeInstalledSkill(skillHomes()))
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

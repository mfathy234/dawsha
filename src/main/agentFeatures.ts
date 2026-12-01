/** Reads and writes the Claude Code switches in the `env` object of settings.json. Only that one file is touched, and never when it is not valid JSON. */
import { existsSync } from 'node:fs'
import { mkdir, rename, rm, writeFile } from 'node:fs/promises'
import { homedir } from 'node:os'
import { dirname, join } from 'node:path'
import { ipcMain, type BrowserWindow, type IpcMainInvokeEvent } from 'electron'
import { AGENT_FEATURES_IPC, AGENT_FEATURES_TEXT, featureStates, mergeFeature, parseClaudeSettings, validFeatureRequest, type AgentFeature, type FeaturesResult } from '../shared/agentFeatures'
import { readSnapshot, saveAtomically } from './mcpFiles'

/** ~/.claude/settings.json, or the folder CLAUDE_CONFIG_DIR names. DAWSHA_CLAUDE_HOME stands in for the home folder in tests. */
export function claudeSettingsPath(env: NodeJS.ProcessEnv = process.env, home: string = env.USERPROFILE ?? homedir()): string {
  if (env.DAWSHA_CLAUDE_HOME) return join(env.DAWSHA_CLAUDE_HOME, '.claude', 'settings.json')
  return join(env.CLAUDE_CONFIG_DIR ?? join(home, '.claude'), 'settings.json')
}

export async function readFeatures(file: string): Promise<FeaturesResult> {
  const snapshot = await readSnapshot(file)
  if (!snapshot && existsSync(file)) return { ok: false, error: AGENT_FEATURES_TEXT.unreadable, file }
  const parsed = parseClaudeSettings(snapshot?.text ?? '')
  return parsed.ok ? { ok: true, states: featureStates(parsed.env), file } : { ok: false, error: parsed.error, file }
}

async function createFile(file: string, text: string): Promise<boolean> {
  const temp = `${file}.dawsha-tmp`
  try {
    await mkdir(dirname(file), { recursive: true })
    await writeFile(temp, text, 'utf8')
    await rename(temp, file)
    return true
  } catch {
    await rm(temp, { force: true }).catch(() => undefined)
    return false
  }
}

export async function writeFeature(file: string, feature: AgentFeature, on: boolean): Promise<FeaturesResult> {
  const snapshot = await readSnapshot(file)
  if (!snapshot && existsSync(file)) return { ok: false, error: AGENT_FEATURES_TEXT.unreadable, file }
  const merged = mergeFeature(snapshot?.text ?? '', feature, on)
  if (!merged.ok) return { ok: false, error: merged.error, file }
  if (snapshot) {
    const saved = await saveAtomically(file, merged.text, snapshot)
    if (!saved.ok) return { ok: false, error: saved.error, file }
  } else if (!(await createFile(file, merged.text))) {
    return { ok: false, error: AGENT_FEATURES_TEXT.unsaved, file }
  }
  return readFeatures(file)
}

const fromAppWindow = (window: BrowserWindow | null, event: IpcMainInvokeEvent): boolean =>
  !!window && !window.isDestroyed() && event.sender === window.webContents && event.senderFrame === window.webContents.mainFrame

/** Requests name a switch by id and carry no path: the file is always the one claudeSettingsPath finds. */
export function registerAgentFeaturesIpc(getWindow: () => BrowserWindow | null): void {
  const refusal = (): FeaturesResult => ({ ok: false, error: AGENT_FEATURES_TEXT.badRequest, file: '' })
  ipcMain.handle(AGENT_FEATURES_IPC.list, (event) => (fromAppWindow(getWindow(), event) ? readFeatures(claudeSettingsPath()) : refusal()))
  ipcMain.handle(AGENT_FEATURES_IPC.set, (event, raw: unknown) => {
    const request = validFeatureRequest(raw)
    if (!fromAppWindow(getWindow(), event) || !request) return refusal()
    return writeFeature(claudeSettingsPath(), request.feature, request.on)
  })
}

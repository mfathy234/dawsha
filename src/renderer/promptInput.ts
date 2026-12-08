import { api } from './api'
import { allowSessionPrompt, notePromptSubmitted } from './promptGuard'

const awaitingSetup = new Set<string>()

/** A successful spawn may still be running setup; the CLI receives its first prompt after that gate. */
export async function noteInitialPrompt(tabId: string): Promise<void> {
  awaitingSetup.add(tabId)
  try {
    const setup = await api.getTerminalSetup(tabId)
    initialPromptSetupChanged(tabId, setup)
  } catch { awaitingSetup.delete(tabId) }
}

export function initialPromptSetupChanged(tabId: string, setup: { phase: string } | null): void {
  if (setup || !awaitingSetup.delete(tabId)) return
  notePromptSubmitted(tabId)
}

export function forgetInitialPrompt(tabId: string): void {
  awaitingSetup.delete(tabId)
}

/** Legacy startup text uses this gate too; a draft without Enter never starts a notice timer. */
export function writeSessionInput(tabId: string, text: string): boolean {
  if (!text || !allowSessionPrompt(tabId)) return false
  api.write(tabId, text)
  if (/[\r\n]/.test(text)) notePromptSubmitted(tabId)
  return true
}

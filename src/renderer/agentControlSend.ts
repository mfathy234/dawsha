import type { TabAgent } from '../shared/types'
import { sendChatMessage } from './chat/chatActions'
import { strictPromptRefusal } from './promptGuard'

/** Types a message into a session the way the chat box does, and presses Enter only if no approval appeared in between. */
export function chatSendTo(tabId: string, agent: TabAgent, text: string): void {
  sendChatMessage(tabId, agent, text, () => strictPromptRefusal(tabId) === null)
}

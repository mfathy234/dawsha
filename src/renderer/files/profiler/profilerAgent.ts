import { sendToAgent } from '../../agentSendPicker'
import { toast } from '../../components/toast'

export function askAgentAboutProfile(anchor: HTMLElement, folder: string | null, prompt: string | null): void {
  if (!prompt) return toast('Open a trace or compare two heap snapshots first.', 'info')
  sendToAgent({ text: prompt, folder, anchor, label: 'Send profile to agent' })
}

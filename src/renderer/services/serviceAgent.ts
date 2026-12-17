import { formatServiceDebugPrompt, parseHttpRow, rowsForAgent } from '../../shared/agentHandoff'
import type { LogRow } from '../../shared/serviceLogs'
import { sendToAgent } from '../agentSendPicker'
import { toast } from '../components/toast'

export { rowCanAsk } from '../../shared/agentHandoff'

export interface ServiceTarget {
  name: string
  port?: number
  container?: string
  project?: { name: string; folder: string }
}

export function askAgentAboutService(anchor: HTMLElement, target: ServiceTarget, rows: readonly LogRow[], row?: LogRow): void {
  if (rows.length === 0 && !row) return toast('There are no log lines to send yet.', 'info')
  const request = row ? parseHttpRow(row.message) : null
  const lines = row && !request ? [row.message] : rowsForAgent(rows).map((entry) => entry.message)
  const text = formatServiceDebugPrompt({ service: target.name, port: target.port, container: target.container, project: target.project?.name, request: request ?? undefined, logs: lines })
  sendToAgent({ text, folder: target.project?.folder, anchor, label: 'Send logs to agent' })
}

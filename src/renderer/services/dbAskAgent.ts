import { formatDbSchemaPrompt } from '../../shared/agentHandoff'
import { ENGINE_LABELS } from '../../shared/dbConnections'
import { sendToAgent } from '../agentSendPicker'
import { toast } from '../components/toast'
import { h } from '../dom'
import { dbState } from './dbState'

export async function askAgentAboutTable(anchor: HTMLElement): Promise<void> {
  const connection = dbState.current
  const { schema, table } = dbState.selection
  if (!connection || table === '') return toast('Pick a table first.', 'info')
  const result = await dbState.columns(connection.id, schema, table, dbState.database)
  if ('error' in result) return toast(`Could not read the columns of ${table}: ${result.error}`)
  const text = formatDbSchemaPrompt({ engine: ENGINE_LABELS[connection.engine], database: dbState.database, schema, table, columns: result.columns })
  sendToAgent({ text, anchor, label: 'Send schema to agent' })
}

/** The toolbar button: it stays disabled until a table is picked. Call `sync` after the selection changes. */
export function dbAskAgentButton(): { el: HTMLButtonElement; sync: () => void } {
  const el = h('button', { type: 'button', class: 'btn small', id: 'db-ask-agent', title: 'Add this table and its columns to a session prompt', disabled: true, onClick: () => void askAgentAboutTable(el) }, 'Ask agent')
  return { el, sync: () => { el.disabled = !dbState.current || dbState.selection.table === '' } }
}

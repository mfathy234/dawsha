import { api } from '../../api'
import { confirmDialog } from '../../components/dialogs'
import { h } from '../../dom'
import { trustText, type TrustRequest } from './trustText'

export type { TrustRequest } from './trustText'

/** Asks whether a configuration saved in the project may run: trusted once main stored it, stale when the file changed meanwhile. */
export async function askTrust(folder: string, request: TrustRequest): Promise<'trusted' | 'cancelled' | 'stale'> {
  const text = trustText(request)
  const content = h('dl', { class: 'run-trust', id: 'run-trust' },
    ...text.lines.flatMap((line) => [h('dt', {}, line.label), h('dd', { class: 'mono' }, line.value)]))
  const sure = await confirmDialog({ title: text.title, body: text.body, confirmLabel: text.confirmLabel, danger: false, content })
  if (!sure) return 'cancelled'
  const stored = await api.debug.trustConfig(folder, request.configId, request.hash).catch(() => false)
  return stored ? 'trusted' : 'stale'
}

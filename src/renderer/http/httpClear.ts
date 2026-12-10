import { confirmDialog } from '../components/dialogs'
import { toast } from '../components/toast'
import { http } from './httpClient'
import { httpUi } from './httpState'
import { refreshHistory } from './httpActions'

export async function clearHistoryFlow(): Promise<void> {
  const count = httpUi.state.history.length
  const label = count === 1 ? '1 request' : `${count} requests`
  const ok = await confirmDialog({ title: 'Clear history?', body: `This removes the history of ${label} sent from this workspace, including calls agents made. Collections are not touched.`, confirmLabel: `Clear ${label}` })
  if (!ok) return
  await http().clearHistory(httpUi.state.projectDir)
  await refreshHistory()
  toast('History cleared.', 'info')
}

export async function clearCookiesFlow(): Promise<void> {
  const cookies = await http().cookies(httpUi.state.projectDir)
  const label = cookies.length === 1 ? '1 cookie' : `${cookies.length} cookies`
  const ok = await confirmDialog({ title: 'Clear cookies?', body: `This deletes ${label} from the cookie jar. Requests that rely on a session will need to sign in again.`, confirmLabel: `Delete ${label}` })
  if (!ok) return
  await http().clearCookies(httpUi.state.projectDir)
  toast('Cookies cleared.', 'info')
}

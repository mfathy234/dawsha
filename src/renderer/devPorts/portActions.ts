import { portUrl, type DevPort } from '../../shared/devPorts'
import { showView } from '../actions'
import { api } from '../api'
import { toast } from '../components/toast'
import { confirmDialog } from '../components/dialogs'
import { requestFilesCommand } from '../files/filesActions'
import { devPortsStore } from './devPortsStore'

const BROWSER_TAB_DELAY_MS = 120

export const openPort = (port: number | DevPort): void => { void api.openExternal(portUrl(port)).catch(() => toast('Could not open that in the browser.', 'error')) }

/** Shows the page in Dawsha's own Browser tab (Files, bottom panel). */
export function openPortInDawsha(port: number | DevPort): void {
  showView('files')
  window.setTimeout(() => {
    requestFilesCommand('show-browser')
    window.setTimeout(() => void api.tools.browser({ type: 'navigate', url: portUrl(port) }), BROWSER_TAB_DELAY_MS)
  }, BROWSER_TAB_DELAY_MS)
}

export const copyPortUrl = (port: number | DevPort): void => {
  void api.writeClipboard(portUrl(port)).then(() => toast('Copied the address.', 'info'), () => toast('Could not copy.', 'error'))
}

/** Asks first, naming the process and the port; cancelling does nothing. The main process checks the pid again before it ends anything. */
export async function stopPort(port: DevPort, owner: string | null): Promise<void> {
  const body = owner
    ? `This ends ${port.name} (PID ${port.pid}), started by ${owner}, and anything it started. Anything it has not saved is lost.`
    : `Dawsha did not start this process. Stopping it ends ${port.name} (PID ${port.pid}) and anything it started, for everything that uses port ${port.port}.`
  const confirmed = await confirmDialog({ title: `Stop ${port.name} on port ${port.port}?`, body, confirmLabel: `Stop ${port.name} on :${port.port}` })
  if (!confirmed) return
  const result = await api.stopDevPort(port.pid, port.port, port.startedAt).catch(() => ({ ok: false as const, error: `Could not stop ${port.name}.` }))
  toast(result.ok ? `Stopped ${port.name} on :${port.port}.` : result.error, result.ok ? 'info' : 'error', undefined, { source: 'service', target: { type: 'view', view: 'services' } })
  void devPortsStore.refresh()
}

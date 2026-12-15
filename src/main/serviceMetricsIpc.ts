import { ipcMain, type BrowserWindow } from 'electron'
import { MAX_WATCHED_PIDS, type LiveSnapshot } from '../shared/processSample'
import { IPC } from '../shared/ipc'
import { liveSampler } from './processSampler'

const EMPTY: LiveSnapshot = { at: 0, processes: [], containers: [] }

/** Live CPU and memory for what the Performance tab shows. The renderer's calls are the lease: it stops asking, the sampling stops. */
export function registerServiceMetricsIpc(getWindow: () => BrowserWindow | null): void {
  ipcMain.handle(IPC.serviceMetrics, (event, pids: unknown, containers: unknown): LiveSnapshot => {
    const win = getWindow()
    if (!win || win.isDestroyed() || event.sender !== win.webContents || event.senderFrame !== win.webContents.mainFrame) return EMPTY
    if (!Array.isArray(pids) || !Array.isArray(containers) || pids.length > MAX_WATCHED_PIDS || containers.length > MAX_WATCHED_PIDS) return EMPTY
    return liveSampler.touch(
      pids.filter((pid): pid is number => typeof pid === 'number'),
      containers.filter((id): id is string => typeof id === 'string')
    )
  })
}

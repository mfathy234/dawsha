import { app, ipcMain } from 'electron'
import { IPC } from '../shared/ipc'
import { LAYOUT_SNAPSHOT_INTERVAL } from '../shared/layoutSnapshots'
import type { SettingsStore } from './settingsStore'

export function registerLayoutSnapshots(settings: SettingsStore): void {
  ipcMain.handle(IPC.layoutSnapshotsList, () => settings.layoutSnapshots())
  settings.captureLayoutSnapshot()
  const timer = setInterval(() => settings.captureLayoutSnapshot(), LAYOUT_SNAPSHOT_INTERVAL)
  timer.unref()
  app.once('will-quit', () => clearInterval(timer))
}

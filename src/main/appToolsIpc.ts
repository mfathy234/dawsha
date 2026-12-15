import { clipboard, ipcMain, safeStorage, type BrowserWindow } from 'electron'
import { join } from 'node:path'
import { APP_TOOLS_IPC } from '../shared/appTools'
import { sanitizeClips, type ClipEntry } from '../shared/clipboardHistory'
import { sanitizeStoredNotifications, type StoredNotification } from '../shared/notifications'
import { ClipboardHistory } from './clipboardHistory'
import { setClipboardTap } from './clipboardTap'
import { secretCipher } from './secretCipher'
import { DataFile } from './dataFile'
import type { SettingsStore } from './settingsStore'

const fromAppWindow = (window: BrowserWindow | null, event: Electron.IpcMainEvent | Electron.IpcMainInvokeEvent): boolean =>
  !!window && !window.isDestroyed() && event.sender === window.webContents && event.senderFrame === window.webContents.mainFrame

const encryptionAvailable = (): boolean => safeStorage.isEncryptionAvailable() && !(process.platform === 'linux' && safeStorage.getSelectedStorageBackend() === 'basic_text')

/** The notification center's history and the clipboard history, each in its own file. Returns the quit-time flush. */
export function registerAppToolsIpc(getWindow: () => BrowserWindow | null, userData: string, settings: SettingsStore): () => void {
  const notifications = new DataFile<StoredNotification[]>(join(userData, 'notification-history.json'), {
    encode: (list) => JSON.stringify(list),
    decode: (raw) => sanitizeStoredNotifications(JSON.parse(raw.toString('utf8')))
  })
  const clipFile = new DataFile<ClipEntry[]>(join(userData, 'clipboard-history.bin'), {
    encode: (list) => (encryptionAvailable() ? secretCipher.encryptString(JSON.stringify(list)) : Buffer.alloc(0)),
    decode: (raw) => (raw.length === 0 ? [] : sanitizeClips(JSON.parse(secretCipher.decryptString(raw))))
  })
  const clips = new ClipboardHistory({
    file: clipFile,
    enabled: () => settings.get().clipboardHistory,
    persisted: encryptionAvailable,
    writeText: (text) => clipboard.writeText(text),
    changed: () => { const window = getWindow(); if (window && !window.isDestroyed()) window.webContents.send(APP_TOOLS_IPC.clipChanged) }
  })
  setClipboardTap((text) => clips.record(text))
  ipcMain.handle(APP_TOOLS_IPC.notificationsLoad, async (event) => (fromAppWindow(getWindow(), event) ? (await notifications.load()) ?? [] : []))
  ipcMain.on(APP_TOOLS_IPC.notificationsSave, (event, list: unknown) => {
    if (fromAppWindow(getWindow(), event)) notifications.save(sanitizeStoredNotifications(list))
  })
  const guarded = <T>(event: Electron.IpcMainInvokeEvent, fallback: T, run: () => Promise<T>): Promise<T> => (fromAppWindow(getWindow(), event) ? run() : Promise.resolve(fallback))
  ipcMain.handle(APP_TOOLS_IPC.clipPage, (event, request) => guarded(event, { items: [], total: 0, pinned: 0, all: 0, persisted: true }, () => clips.page(request)))
  ipcMain.handle(APP_TOOLS_IPC.clipText, (event, id: unknown) => guarded(event, null, () => clips.text(String(id))))
  ipcMain.handle(APP_TOOLS_IPC.clipCopy, (event, id: unknown) => guarded(event, false, () => clips.copy(String(id))))
  ipcMain.handle(APP_TOOLS_IPC.clipPin, (event, id: unknown) => guarded(event, undefined, () => clips.togglePin(String(id))))
  ipcMain.handle(APP_TOOLS_IPC.clipRemove, (event, id: unknown) => guarded(event, undefined, () => clips.remove(String(id))))
  ipcMain.handle(APP_TOOLS_IPC.clipClear, (event) => guarded(event, 0, () => clips.clearUnpinned()))
  ipcMain.on(APP_TOOLS_IPC.clipNote, (event, text: unknown) => {
    if (fromAppWindow(getWindow(), event) && typeof text === 'string') clips.record(text)
  })
  return () => {
    notifications.flushSync()
    clipFile.flushSync()
  }
}

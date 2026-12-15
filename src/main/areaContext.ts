import { ipcMain, type BrowserWindow, type IpcMainInvokeEvent } from 'electron'

export interface AreaIpcContext {
  known: (folder: unknown) => Promise<string | null>
  window: () => BrowserWindow | null
}

/** True only for the main frame of the application window; a page loaded elsewhere cannot reach an area's handlers. */
export function fromAppWindow(context: AreaIpcContext, event: IpcMainInvokeEvent): boolean {
  const window = context.window()
  return !!window && !window.isDestroyed() && event.sender === window.webContents && event.senderFrame === window.webContents.mainFrame
}

/** `ipcMain.handle` that refuses every sender but the application window. */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export function handleOwned(context: AreaIpcContext, channel: string, listener: (event: IpcMainInvokeEvent, ...args: any[]) => unknown): void {
  ipcMain.handle(channel, (event, ...args) => {
    if (!fromAppWindow(context, event)) throw new Error('This is only available in the application window.')
    return listener(event, ...args)
  })
}

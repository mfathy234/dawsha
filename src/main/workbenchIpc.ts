import { ipcMain } from 'electron'
import { WORKBENCH_IPC } from '../shared/workbenchIpc'
import { DEFAULT_ENCODING, isKnownEncoding } from '../shared/textEncodings'
import { readProjectFile, readProjectHead, writeProjectFile } from './gitWorkspace'
import type { AreaIpcContext } from './areaContext'

const refused = { ok: false as const, error: 'Not a project folder.' }
const encodingOf = (value: unknown): string => (isKnownEncoding(value) ? value : DEFAULT_ENCODING)

export function registerWorkbenchIpc(context: AreaIpcContext): void {
  ipcMain.handle(WORKBENCH_IPC.readFile, async (_event, folder: unknown, path: unknown, encoding: unknown) => {
    const root = await context.known(folder)
    return root ? readProjectFile(root, path, encodingOf(encoding)) : refused
  })
  ipcMain.handle(WORKBENCH_IPC.readHead, async (_event, folder: unknown, path: unknown, encoding: unknown) => {
    const root = await context.known(folder)
    return root ? readProjectHead(root, path, encodingOf(encoding)) : refused
  })
  ipcMain.handle(WORKBENCH_IPC.writeFile, async (_event, folder: unknown, path: unknown, text: unknown, mtime: unknown, encoding: unknown, sourceEncoding: unknown) => {
    const root = await context.known(folder)
    return root ? writeProjectFile(root, path, text, mtime, undefined, encodingOf(encoding), encodingOf(sourceEncoding ?? encoding)) : refused
  })
}

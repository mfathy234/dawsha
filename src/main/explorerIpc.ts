import { EXPLORER_IPC, type EntryKind } from '../shared/explorerIpc'
import { handleOwned, type AreaIpcContext } from './areaContext'
import { createEntry, moveEntry } from './explorer/fileOps'
import { listProject, probePaths } from './explorer/listing'

const refused = { ok: false as const, error: 'Not a project folder.' }

export function registerExplorerIpc(context: AreaIpcContext): void {
  handleOwned(context, EXPLORER_IPC.list, async (_event, folder: unknown, showIgnored: unknown) => {
    const root = await context.known(folder)
    return root ? listProject(root, showIgnored === true) : refused
  })
  handleOwned(context, EXPLORER_IPC.probe, async (_event, folder: unknown, paths: unknown) => {
    const root = await context.known(folder)
    return root ? probePaths(root, paths) : refused
  })
  handleOwned(context, EXPLORER_IPC.create, async (_event, folder: unknown, path: unknown, kind: unknown) => {
    const root = await context.known(folder)
    return root ? createEntry(root, path, kind as EntryKind) : refused
  })
  handleOwned(context, EXPLORER_IPC.move, async (_event, folder: unknown, from: unknown, to: unknown) => {
    const root = await context.known(folder)
    return root ? moveEntry(root, from, to) : refused
  })
}

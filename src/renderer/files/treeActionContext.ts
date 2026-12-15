import type { FilesContext } from './filesContext'
import type { TreeActionContext } from './treeActionRegistry'
import { toast } from '../components/toast'

/** What registered tree actions get to work with, taken from the current checkout. */
export function treeActionContext(ctx: FilesContext): TreeActionContext {
  const set = ctx.m.set
  return {
    folder: set?.folder ?? '',
    prefix: set?.prefix ?? '',
    projectId: set?.projectId ?? null,
    open: (path) => void ctx.tabs.openFile(path, { pin: true, focus: true }),
    say: (text) => toast(text, 'info')
  }
}

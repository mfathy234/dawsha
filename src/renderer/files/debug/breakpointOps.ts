import { api } from '../../api'
import { debugStore } from './store'

/** Clears every saved breakpoint of the checkout, in every file. */
export function patchBreakpointsAll(): void {
  const folder = debugStore.folder
  const files = Object.keys(debugStore.breakpoints)
  debugStore.breakpoints = {}
  debugStore.notify()
  if (!folder || typeof api.debug?.setBreakpoints !== 'function') return
  for (const file of files) void api.debug.setBreakpoints(folder, file, []).catch(() => undefined)
}

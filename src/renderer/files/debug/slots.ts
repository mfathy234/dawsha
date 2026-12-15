import type { RunApp } from '../../../shared/debug'
import { tabApps } from './model'
import { debugStore } from './store'

export const RUN_SLOTS = 8
export const slotId = (index: number): string => `debug-run-${index}`
export const CONSOLE_ID = 'debug-console'

/** The apps that have an output tab right now, in slot order. */
export const slotApps = (): RunApp[] => tabApps(debugStore.apps, debugStore.folder)

export const panelIdOf = (appId: string): string | null => {
  const index = slotApps().findIndex((app) => app.id === appId)
  return index < 0 ? null : slotId(index)
}

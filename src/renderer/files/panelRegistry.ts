import type { PanelExtra } from './bottomPanel'
import type { FileEditor } from './editorApi'

/** What a bottom-panel tab may ask of the Files view. */
export interface PanelHost {
  /** The checkout the panel is showing, or null when there is none. */
  folder(): string | null
  /** Opens a file of the checkout (relative to its folder) at a line. */
  open(path: string, line: number): void
  send(text: string, anchor: HTMLElement): void
  sessions(): Array<{ paneId: string; title: string; agent: string }>
  sendElement(paneId: string, text: string, imagePath: string): boolean
  /** The editor of the file in view, or null. */
  editor(): FileEditor | null
  /** The repo path of the file in view, or null. */
  activePath(): string | null
}

export interface PanelRegistration {
  id: string
  /** Tabs sort by this, lowest first, after Run and Problems. */
  order: number
  create(host: PanelHost): PanelExtra
}

const registrations = new Map<string, PanelRegistration>()

/** A feature adds its bottom-panel tab here from its own module; the Files view never names it. */
export function registerPanel(registration: PanelRegistration): void {
  registrations.set(registration.id, registration)
}

export function createPanels(host: PanelHost): PanelExtra[] {
  return [...registrations.values()].sort((a, b) => a.order - b.order || a.id.localeCompare(b.id)).map((registration) => registration.create(host))
}

export function registeredPanelIds(): string[] {
  return [...registrations.values()].sort((a, b) => a.order - b.order || a.id.localeCompare(b.id)).map((registration) => registration.id)
}

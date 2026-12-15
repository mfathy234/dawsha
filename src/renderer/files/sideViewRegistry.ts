import type { FileEditor } from './editorApi'
import type { FileDoc } from './fileDoc'

/** What a left-column view may ask of the Files view. */
export interface SideViewHost {
  folder(): string | null
  prefix(): string
  /** The repo path of the file in the editor, or null. */
  activePath(): string | null
  /** Opens a repo path and puts the caret on a line. */
  openAt(path: string, line?: number): void
  say(text: string): void
  /** The editor of the file in view, or null. */
  editor(): FileEditor | null
  /** The open file in view (its save and overwrite), or null. */
  activeDoc(): FileDoc | null
}

/** A view beside Files, Search and Review in the left column. `activate` tells it when it is the one in view. */
export interface SideView {
  id: string
  label: string
  /** The activity rail's icon for it, an SVG string from icons. */
  icon?: string
  el: HTMLElement
  activate(active: boolean): void
  /** The Files view as a whole is shown or hidden; a view with live work stops it while hidden. */
  setVisible?(visible: boolean): void
  /** The project or checkout in Files changed; a view that loaded for the old one loads again. */
  folderChanged?(): void
}

export interface SideViewRegistration {
  id: string
  /** Tabs sort by this, lowest first, after the built-in three. */
  order: number
  create(host: SideViewHost): SideView
}

const registrations = new Map<string, SideViewRegistration>()

/** A feature adds its left-column view here from its own module; the Files view and the Explorer never name it. */
export function registerSideView(registration: SideViewRegistration): void {
  registrations.set(registration.id, registration)
}

export function createSideViews(host: SideViewHost): SideView[] {
  return [...registrations.values()].sort((a, b) => a.order - b.order || a.id.localeCompare(b.id)).map((registration) => registration.create(host))
}

export interface TreeActionTarget {
  path: string
  kind: 'file' | 'folder'
}

/** What a registered action may ask of the Files view. Paths are repo relative, like the tree's. */
export interface TreeActionContext {
  /** The checkout folder. */
  folder: string
  /** The project's place in its repository ("" at the root). */
  prefix: string
  projectId: string | null
  open(path: string): void
  say(text: string): void
}

export interface TreeActionRegistration {
  id: string
  /** Actions sort by this, lowest first, after the built-in menu items. */
  order: number
  appliesTo(target: TreeActionTarget, ctx: TreeActionContext): boolean
  label(target: TreeActionTarget): string
  run(target: TreeActionTarget, ctx: TreeActionContext): void | Promise<void>
}

const registrations = new Map<string, TreeActionRegistration>()

/** A feature adds a context-menu item for tree rows here from its own module; the tree never names it. */
export function registerTreeAction(registration: TreeActionRegistration): void {
  registrations.set(registration.id, registration)
}

/** The actions that apply to a row, in menu order. */
export function treeActionsFor(target: TreeActionTarget, ctx: TreeActionContext): TreeActionRegistration[] {
  return [...registrations.values()]
    .filter((registration) => registration.appliesTo(target, ctx))
    .sort((a, b) => a.order - b.order || a.id.localeCompare(b.id))
}

export function registeredTreeActionIds(): string[] {
  return [...registrations.values()].sort((a, b) => a.order - b.order || a.id.localeCompare(b.id)).map((registration) => registration.id)
}

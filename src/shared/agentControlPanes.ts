/** Puts the new item right after the one it opens beside; at the end when that one is gone. */
export function insertBeside<T extends { id: string }>(items: readonly T[], besideId: string, item: T): T[] {
  const at = items.findIndex((candidate) => candidate.id === besideId)
  return at < 0 ? [...items, item] : [...items.slice(0, at + 1), item, ...items.slice(at + 1)]
}

/** The project whose folder holds the path, the deepest one winning; null when none does. */
export function projectForFolder<T extends { folder: string }>(projects: readonly T[], folder: string, normalize: (path: string) => string): T | null {
  const target = normalize(folder)
  const holders = projects.filter((project) => {
    const root = normalize(project.folder)
    return target === root || target.startsWith(`${root}/`)
  })
  return holders.sort((a, b) => normalize(b.folder).length - normalize(a.folder).length)[0] ?? null
}

export interface ScopePane {
  id: string
  isShell: boolean
  projectId: string | null
  openedByPaneId: string | null
}

/** A session may read a pane it opened, or one in its own project; any other pane needs the person's approval. */
export const canReadWithoutAsking = (caller: ScopePane, target: ScopePane): boolean =>
  target.openedByPaneId === caller.id || (caller.projectId !== null && caller.projectId === target.projectId)

/** What the person sees when an agent opened a pane. */
export const openedByLabel = (agentName: string, projectName: string): string => `${agentName} (${projectName})`

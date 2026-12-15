export interface LspModelContext { folder: string; path: string }

const folders = new Set<string>()
const prefixes = new Map<string, string>()
const listeners = new Set<() => void>()

const normalize = (value: string): string => value.replace(/\\/g, '/').replace(/\/+$/, '').replace(/^\/(?=[a-z]:)/i, '')
const windowsLike = (value: string): boolean => /^\/?[a-z]:/i.test(value)

/** The checkouts whose files the language host serves; the Files view registers the one it shows. */
export function registerLspFolder(folder: string, prefix = ''): void {
  if (!folder) return
  prefixes.set(folder, prefix)
  if (folders.has(folder)) return
  folders.add(folder)
  for (const listener of [...listeners]) listener()
}

export function onLspFolders(listener: () => void): () => void {
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}

/** The project's place in its repository, so a project-relative path from the language host becomes the repo-relative path the tabs use. */
export const lspPrefixOf = (folder: string): string => prefixes.get(folder) ?? ''

export const lspFolders = (): readonly string[] => [...folders]

export function resetLspFolders(): void {
  folders.clear()
  prefixes.clear()
}

/** The checkout folder and project-relative path of a file, matching the longest registered folder; null outside every folder. */
export function resolveLspFile(fsPath: string, registered: Iterable<string> = folders): LspModelContext | null {
  const file = normalize(fsPath)
  let best: string | null = null
  for (const folder of registered) {
    const root = normalize(folder)
    const fold = windowsLike(root) || windowsLike(file)
    const a = fold ? file.toLowerCase() : file
    const b = fold ? root.toLowerCase() : root
    if (a.length > b.length && a.startsWith(`${b}/`) && (!best || root.length > normalize(best).length)) best = folder
  }
  if (!best) return null
  return { folder: best, path: file.slice(normalize(best).length + 1) }
}

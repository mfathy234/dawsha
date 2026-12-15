import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'

export interface WorkspaceTypescript {
  /** The project's own tsserver, when it has one. */
  candidate(folder: string): string | null
  /** True only when the person approved exactly this tsserver path for this project. */
  approved(folder: string, tsserver: string): boolean
  approve(folder: string): string | null
  revoke(folder: string): void
}

export const tsserverOf = (folder: string): string => join(folder, 'node_modules', 'typescript', 'lib', 'tsserver.js')

/** The per-project choice to run the project's own TypeScript, kept in the app's data folder; nothing inside the repository can switch it on. */
export function createWorkspaceTypescript(file: string, exists: (path: string) => boolean = existsSync): WorkspaceTypescript {
  const read = (): Record<string, string> => {
    try {
      const parsed: unknown = JSON.parse(readFileSync(file, 'utf8'))
      return parsed && typeof parsed === 'object' ? Object.fromEntries(Object.entries(parsed).filter((entry): entry is [string, string] => typeof entry[1] === 'string')) : {}
    } catch { return {} }
  }
  const write = (next: Record<string, string>): void => {
    mkdirSync(dirname(file), { recursive: true })
    writeFileSync(file, JSON.stringify(next, null, 2))
  }
  const candidate = (folder: string): string | null => {
    const own = tsserverOf(folder)
    return exists(own) ? own : null
  }
  return {
    candidate,
    approved: (folder, tsserver) => read()[folder] === tsserver && exists(tsserver),
    approve(folder) {
      const own = candidate(folder)
      if (own) write({ ...read(), [folder]: own })
      return own
    },
    revoke(folder) {
      const { [folder]: _removed, ...rest } = read()
      write(rest)
    }
  }
}

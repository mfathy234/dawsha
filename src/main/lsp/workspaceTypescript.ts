import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { basename, dirname, join } from 'node:path'

export interface WorkspaceTypescript {
  /** The project's own tsserver, when it has one. */
  candidate(folder: string): string | null
  /** True only when the person approved exactly this tsserver path for this project and the file is byte for byte what they approved. */
  approved(folder: string, tsserver: string): boolean
  approve(folder: string): string | null
  revoke(folder: string): void
}

interface Approval {
  path: string
  sha256: string
}

const isApproval = (value: unknown): value is Approval => !!value && typeof value === 'object' && typeof (value as Approval).path === 'string' && typeof (value as Approval).sha256 === 'string' && (value as Approval).sha256 !== ''

/** What tsserver.js loads: the files that hold the compiler and the package description, so replacing any of them asks again. */
const IMPLEMENTATION_FILES = ['_tsserver.js', 'typescript.js', 'tsc.js', '../package.json']

const digests = new Map<string, { stamp: string; sha256: string }>()

function digestOf(path: string): string | null {
  try {
    const files = [path, ...IMPLEMENTATION_FILES.map((name) => join(dirname(path), name)).filter((file) => existsSync(file))]
    const stamp = files.map((file) => { const stat = statSync(file); return `${file}:${stat.size}:${stat.mtimeMs}` }).join('|')
    const known = digests.get(path)
    if (known?.stamp === stamp) return known.sha256
    const hash = createHash('sha256')
    for (const file of files) hash.update(basename(file)).update(readFileSync(file))
    const sha256 = hash.digest('hex')
    digests.set(path, { stamp, sha256 })
    return sha256
  } catch { return null }
}

export const tsserverOf = (folder: string): string => join(folder, 'node_modules', 'typescript', 'lib', 'tsserver.js')

/** The per-project choice to run the project's own TypeScript, kept in the app's data folder; nothing inside the repository can switch it on. */
export function createWorkspaceTypescript(file: string, exists: (path: string) => boolean = existsSync): WorkspaceTypescript {
  const read = (): Record<string, Approval> => {
    try {
      const parsed: unknown = JSON.parse(readFileSync(file, 'utf8'))
      return parsed && typeof parsed === 'object' ? Object.fromEntries(Object.entries(parsed).filter((entry): entry is [string, Approval] => isApproval(entry[1]))) : {}
    } catch { return {} }
  }
  const write = (next: Record<string, Approval>): void => {
    mkdirSync(dirname(file), { recursive: true })
    writeFileSync(file, JSON.stringify(next, null, 2))
  }
  const candidate = (folder: string): string | null => {
    const own = tsserverOf(folder)
    return exists(own) ? own : null
  }
  return {
    candidate,
    approved(folder, tsserver) {
      const approval = read()[folder]
      return approval?.path === tsserver && exists(tsserver) && digestOf(tsserver) === approval.sha256
    },
    approve(folder) {
      const own = candidate(folder)
      if (own) write({ ...read(), [folder]: { path: own, sha256: digestOf(own) ?? '' } })
      return own
    },
    revoke(folder) {
      const { [folder]: _removed, ...rest } = read()
      write(rest)
    }
  }
}

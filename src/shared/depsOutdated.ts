export type DepsManager = 'npm' | 'pnpm' | 'yarn' | 'dotnet' | 'pip'
export type BumpKind = 'major' | 'minor' | 'patch' | 'other'

export interface DepsProject {
  id: string
  manager: DepsManager
  /** Folder of the project, relative to the checkout ('' for the root). */
  dir: string
  /** The manifest, relative to the checkout. */
  file: string
  label: string
}

export interface OutdatedPackage {
  name: string
  current: string | null
  wanted: string | null
  latest: string
  /** From the installed version to the latest one. */
  change: BumpKind
}

export interface DepsCommand {
  program: 'npm' | 'pnpm' | 'yarn' | 'dotnet' | 'python'
  args: string[]
}

export const MANAGER_LABEL: Record<DepsManager, string> = { npm: 'npm', pnpm: 'pnpm', yarn: 'Yarn', dotnet: '.NET', pip: 'pip' }

const SEMVER = /(\d+)(?:\.(\d+))?(?:\.(\d+))?/

function parts(version: string): [number, number, number] | null {
  const match = SEMVER.exec(version.replace(/^[^\d]*/, ''))
  return match ? [Number(match[1]), Number(match[2] ?? 0), Number(match[3] ?? 0)] : null
}

export function bumpKind(from: string | null, to: string): BumpKind {
  const a = from ? parts(from) : null
  const b = parts(to)
  if (!a || !b) return 'other'
  if (b[0] !== a[0]) return 'major'
  if (b[1] !== a[1]) return 'minor'
  if (b[2] !== a[2]) return 'patch'
  return 'other'
}

const byName = (a: OutdatedPackage, b: OutdatedPackage): number => a.name.localeCompare(b.name)

function entry(name: string, current: string | null, wanted: string | null, latest: string): OutdatedPackage {
  return { name, current, wanted, latest, change: bumpKind(current, latest) }
}

const text = (value: unknown): string | null => (typeof value === 'string' && value !== '' && value !== 'MISSING' ? value : null)

function fromJsonObject(value: unknown): OutdatedPackage[] {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return []
  const found = new Map<string, OutdatedPackage>()
  for (const [name, raw] of Object.entries(value as Record<string, unknown>)) {
    const item = (Array.isArray(raw) ? raw[0] : raw) as Record<string, unknown> | undefined
    const latest = text(item?.latest)
    if (!item || !latest) continue
    found.set(name, entry(name, text(item.current), text(item.wanted), latest))
  }
  return [...found.values()].sort(byName)
}

/** `npm outdated --json` and `pnpm outdated --format json`: an object keyed by package name. */
export function parseNpmOutdated(output: string): OutdatedPackage[] {
  const trimmed = output.trim()
  if (!trimmed) return []
  try {
    return fromJsonObject(JSON.parse(trimmed))
  } catch {
    return []
  }
}

/** `yarn outdated --json` (classic): one JSON object per line, the table among them. */
export function parseYarnOutdated(output: string): OutdatedPackage[] {
  for (const line of output.split(/\r?\n/)) {
    try {
      const row = JSON.parse(line) as { type?: string; data?: { head?: string[]; body?: string[][] } }
      if (row.type !== 'table' || !row.data?.head || !row.data.body) continue
      const column = (name: string): number => row.data!.head!.indexOf(name)
      const [pkg, current, wanted, latest] = [column('Package'), column('Current'), column('Wanted'), column('Latest')]
      return row.data.body.filter((cells) => cells[pkg] && cells[latest]).map((cells) => entry(cells[pkg], text(cells[current]), text(cells[wanted]), cells[latest])).sort(byName)
    } catch {
      continue
    }
  }
  return []
}

/** `pip list --outdated --format=json`: the wanted version is the latest one. */
export function parsePipOutdated(output: string, only?: ReadonlySet<string>): OutdatedPackage[] {
  try {
    const rows = JSON.parse(output.trim() || '[]') as Array<{ name?: string; version?: string; latest_version?: string }>
    if (!Array.isArray(rows)) return []
    return rows
      .filter((row) => row.name && row.latest_version && (!only || only.has(normalisePipName(row.name))))
      .map((row) => entry(row.name as string, text(row.version), text(row.latest_version), row.latest_version as string))
      .sort(byName)
  } catch {
    return []
  }
}

export const normalisePipName = (name: string): string => name.toLowerCase().replace(/[-_.]+/g, '-')

/** The package names a requirements file pins or lists. */
export function requirementNames(content: string): Set<string> {
  const names = new Set<string>()
  for (const raw of content.split(/\r?\n/)) {
    const line = raw.replace(/\s+#.*$/, '').trim()
    if (!line || line.startsWith('#') || line.startsWith('-')) continue
    const match = /^([A-Za-z0-9][A-Za-z0-9._-]*)/.exec(line)
    if (match) names.add(normalisePipName(match[1]))
  }
  return names
}

/** `dotnet list package --outdated`: rows such as `   > Newtonsoft.Json   12.0.1   12.0.1   13.0.3`. */
export function parseDotnetOutdated(output: string): OutdatedPackage[] {
  const found = new Map<string, OutdatedPackage>()
  for (const line of output.split(/\r?\n/)) {
    const match = /^\s*>\s+(\S+)\s+(.*)$/.exec(line)
    if (!match) continue
    const cells = match[2].replace(/\(D\)/g, '').trim().split(/\s+/).filter(Boolean)
    if (cells.length < 2) continue
    const latest = cells[cells.length - 1]
    const resolved = cells[cells.length - 2]
    if (!/\d/.test(latest) || latest === resolved) continue
    found.set(match[1], entry(match[1], resolved, latest, latest))
  }
  return [...found.values()].sort(byName)
}

export function checkCommand(manager: DepsManager, file: string): DepsCommand {
  switch (manager) {
    case 'npm': return { program: 'npm', args: ['outdated', '--json'] }
    case 'pnpm': return { program: 'pnpm', args: ['outdated', '--format', 'json'] }
    case 'yarn': return { program: 'yarn', args: ['outdated', '--json'] }
    case 'dotnet': return { program: 'dotnet', args: ['list', file, 'package', '--outdated'] }
    case 'pip': return { program: 'python', args: ['-m', 'pip', 'list', '--outdated', '--format=json'] }
  }
}

export function parseOutdated(manager: DepsManager, output: string, requirements?: ReadonlySet<string>): OutdatedPackage[] {
  switch (manager) {
    case 'npm':
    case 'pnpm': return parseNpmOutdated(output)
    case 'yarn': return parseYarnOutdated(output)
    case 'dotnet': return parseDotnetOutdated(output)
    case 'pip': return parsePipOutdated(output, requirements && requirements.size > 0 ? requirements : undefined)
  }
}

const NAME: Record<DepsManager, RegExp> = {
  npm: /^(@[a-z0-9~][a-z0-9._~-]*\/)?[a-z0-9~][a-z0-9._~-]*$/i,
  pnpm: /^(@[a-z0-9~][a-z0-9._~-]*\/)?[a-z0-9~][a-z0-9._~-]*$/i,
  yarn: /^(@[a-z0-9~][a-z0-9._~-]*\/)?[a-z0-9~][a-z0-9._~-]*$/i,
  dotnet: /^[A-Za-z0-9][A-Za-z0-9._-]*$/,
  pip: /^[A-Za-z0-9][A-Za-z0-9._-]*$/
}
const VERSION = /^[0-9A-Za-z][0-9A-Za-z.+_~-]*$/

export const safePackage = (manager: DepsManager, name: string, version: string): boolean => name.length <= 214 && version.length <= 64 && NAME[manager].test(name) && VERSION.test(version)

export interface UpdateTarget {
  name: string
  version: string
}

/** The commands that move the chosen packages to the chosen versions. Names and versions are checked before any command is built. */
export function updateCommands(manager: DepsManager, file: string, targets: readonly UpdateTarget[]): DepsCommand[] {
  if (targets.length === 0) return []
  if (targets.some((target) => !safePackage(manager, target.name, target.version))) throw new Error('A package name or version is not valid.')
  const specs = targets.map((target) => `${target.name}@${target.version}`)
  switch (manager) {
    case 'npm': return [{ program: 'npm', args: ['install', ...specs] }]
    case 'pnpm': return [{ program: 'pnpm', args: ['update', ...specs] }]
    case 'yarn': return [{ program: 'yarn', args: ['upgrade', ...specs] }]
    case 'dotnet': return targets.map((target) => ({ program: 'dotnet', args: ['add', file, 'package', target.name, '--version', target.version] }))
    case 'pip': return [{ program: 'python', args: ['-m', 'pip', 'install', '--upgrade', ...targets.map((target) => `${target.name}==${target.version}`)] }]
  }
}

export const displayCommand = (command: DepsCommand): string => [command.program === 'python' ? 'python' : command.program, ...command.args.map((arg) => (/[\s"]/.test(arg) ? JSON.stringify(arg) : arg))].join(' ')

const SKIPPED_DIRS = new Set(['node_modules', '.git', 'bin', 'obj', 'dist', 'out', 'build', '.vs', '.idea', '.next', '.nuxt', 'target', 'vendor', '.venv', 'venv', '__pycache__', 'coverage'])
export const isSkippedDir = (name: string): boolean => SKIPPED_DIRS.has(name)

const dirOf = (path: string): string => (path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '')
const baseOf = (path: string): string => path.slice(path.lastIndexOf('/') + 1)

/** Package projects found among the files of a checkout (paths relative to it, with forward slashes). */
export function detectProjects(files: readonly string[], limit = 12): DepsProject[] {
  const set = new Set(files)
  const projects: DepsProject[] = []
  const nameOf = (dir: string, fallback: string): string => (dir === '' ? fallback : dir)
  for (const file of [...files].sort()) {
    const base = baseOf(file)
    const dir = dirOf(file)
    const at = (name: string): string => (dir === '' ? name : `${dir}/${name}`)
    if (base === 'package.json') {
      const manager: DepsManager = set.has(at('pnpm-lock.yaml')) ? 'pnpm' : set.has(at('yarn.lock')) ? 'yarn' : 'npm'
      projects.push({ id: `${manager}:${file}`, manager, dir, file, label: nameOf(dir, 'package.json') })
    } else if (/\.(cs|fs|vb)proj$/i.test(base)) {
      projects.push({ id: `dotnet:${file}`, manager: 'dotnet', dir, file, label: file })
    } else if (base === 'requirements.txt' || (base === 'pyproject.toml' && !set.has(at('requirements.txt')))) {
      projects.push({ id: `pip:${file}`, manager: 'pip', dir, file, label: nameOf(dir, base) })
    }
  }
  return projects.slice(0, limit)
}

export const countByChange = (packages: readonly OutdatedPackage[], change: BumpKind): number => packages.filter((pkg) => pkg.change === change).length

/** The message of an npm or pnpm failure that came back as JSON (`{"error":{"summary":...}}`), or null. */
export function npmOutdatedError(output: string): string | null {
  try {
    const value = JSON.parse(output.trim()) as { error?: { summary?: string; detail?: string; code?: string } }
    const error = value && typeof value === 'object' && !Array.isArray(value) ? value.error : undefined
    if (error && typeof error === 'object') return error.summary ?? error.detail ?? error.code ?? 'The check failed.'
  } catch {
    return null
  }
  return null
}

export const agoText = (at: number, now: number = Date.now()): string => {
  const minutes = Math.floor((now - at) / 60_000)
  return minutes < 1 ? 'just now' : `${minutes} min ago`
}

/** Package names for a button or a sentence: all of them up to two, then "and N more". */
export function namesOf(names: readonly string[]): string {
  if (names.length <= 2) return names.join(' and ')
  return `${names.slice(0, 2).join(', ')} and ${names.length - 2} more`
}

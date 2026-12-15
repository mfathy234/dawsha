import { open, readdir, realpath } from 'node:fs/promises'
import { basename, posix } from 'node:path'
import type { CustomConfigInput, RunConfig, RunConfigList } from '../../shared/debug'
import { discoverRunCommands, parseRunJson } from '../runCommands/discovery'
import { runPath } from '../runCommands/paths'
import { customId, fromInput, readStored, RUN_FILE, writeStored, type StoredConfig } from './configFile'

/** A configuration with what main needs to build its debug and Hot Reload launches. The renderer only gets the RunConfig part. */
export interface ResolvedConfig extends RunConfig {
  project?: string
  profile?: string
  /** Arguments after `--` from launchSettings (commandLineArgs). */
  appArgs: string[]
  manager?: string
  script?: string
  pyFile?: string
  /** A JavaScript test runner started under the debugger: the script it runs and its arguments. */
  testLaunch?: { program: string; args: string[] }
}

const slash = (value: string): string => value.replace(/\\/g, '/')
const quote = (value: string): string => (/\s/.test(value) ? JSON.stringify(value) : value)
const MAX_SOURCE = 262144

async function readText(folder: string, rel: string): Promise<string | null> {
  try {
    const file = await runPath(folder, rel)
    const handle = await open(file, 'r')
    try {
      const buffer = Buffer.alloc(MAX_SOURCE + 1)
      const { bytesRead } = await handle.read(buffer, 0, buffer.length, 0)
      return bytesRead > MAX_SOURCE ? null : buffer.toString('utf8', 0, bytesRead)
    } finally { await handle.close() }
  } catch { return null }
}

/** The 1-based line a C# program starts on: `Main`, or the first top-level statement. */
export function findEntryLine(source: string): number | null {
  const lines = source.split(/\r?\n/)
  const main = lines.findIndex((line) => /\bstatic\s+(?:async\s+)?(?:void|int|Task|Task<int>)\s+Main\s*\(/.test(line))
  if (main >= 0) return main + 1
  let inBlock = false
  for (let index = 0; index < lines.length; index++) {
    const line = lines[index].trim()
    if (inBlock) { if (line.includes('*/')) inBlock = false; continue }
    if (line.startsWith('/*')) { inBlock = !line.includes('*/'); continue }
    if (!line || line.startsWith('//') || line.startsWith('#') || /^(?:global\s+)?using\b/.test(line) || /^namespace\s+[\w.]+\s*;/.test(line)) continue
    if (/^(?:public\s+|internal\s+)?(?:static\s+|sealed\s+|abstract\s+|partial\s+)*(?:class|record|struct|interface|enum)\b/.test(line) || line.startsWith('namespace')) return null
    return index + 1
  }
  return null
}

/** Splits `https://a:1;http://b:2` and keeps the first address. */
export const firstUrl = (value: unknown): string | undefined => (typeof value === 'string' ? value.split(';').map((part) => part.trim()).find((part) => /^https?:\/\//i.test(part)) : undefined)

const GUESS_PORT: Array<[RegExp, number]> = [[/\bng\s+serve\b/, 4200], [/\bvite\b/, 5173], [/\bnext\b/, 3000], [/\bnuxt\b/, 3000]]
/** The address a package script is likely to listen on, from its command text. */
export function guessScriptUrl(command: string): string | undefined {
  const explicit = /(?:--port|-p)[ =](\d{2,5})\b/.exec(command)?.[1]
  const port = explicit ? Number(explicit) : GUESS_PORT.find(([pattern]) => pattern.test(command))?.[1]
  return port ? `http://localhost:${port}` : undefined
}

export function parseComposeServices(source: string): string[] {
  const lines = source.split(/\r?\n/)
  const start = lines.findIndex((line) => /^services\s*:/.test(line))
  if (start < 0) return []
  const names: string[] = []
  let indent = -1
  for (const line of lines.slice(start + 1)) {
    if (!line.trim() || line.trim().startsWith('#')) continue
    const spaces = line.length - line.trimStart().length
    if (spaces === 0) break
    if (indent < 0) indent = spaces
    if (spaces === indent) {
      const name = /^["']?([A-Za-z0-9][\w.-]*)["']?\s*:/.exec(line.trim())?.[1]
      if (name) names.push(name)
    }
  }
  return names.slice(0, 40)
}

async function solutionName(folder: string): Promise<string | null> {
  try {
    const names = await readdir(folder)
    return names.find((name) => /\.slnx?$/i.test(name)) ?? null
  } catch { return null }
}

interface Profile { commandName?: unknown; applicationUrl?: unknown; environmentVariables?: unknown; commandLineArgs?: unknown }

async function readProfiles(folder: string, project: string): Promise<Record<string, Profile>> {
  const text = await readText(folder, posix.join(posix.dirname(project), 'Properties', 'launchSettings.json'))
  if (!text) return {}
  try {
    const json = parseRunJson(text) as { profiles?: Record<string, Profile> }
    return json.profiles && typeof json.profiles === 'object' ? json.profiles : {}
  } catch { return {} }
}

const envOf = (value: unknown): Record<string, string> => {
  const env: Record<string, string> = {}
  if (value && typeof value === 'object') for (const [key, entry] of Object.entries(value)) if (typeof entry === 'string' && /^[A-Za-z_]\w*$/.test(key)) env[key] = entry
  return env
}

/** Splits a command line like a shell would for plain words and double or single quotes. */
export function splitCommandLine(value: string): string[] {
  return [...value.matchAll(/"([^"]*)"|'([^']*)'|(\S+)/g)].map((match) => match[1] ?? match[2] ?? match[3])
}

export async function detectConfigs(folder: string): Promise<{ configs: ResolvedConfig[]; warnings: string[] }> {
  const root = await realpath(folder)
  const detected = await discoverRunCommands(root)
  const warnings = [...detected.warnings]
  const configs: ResolvedConfig[] = []
  const sln = await solutionName(root)
  const profileCache = new Map<string, Promise<Record<string, Profile>>>()
  const packageText = new Map<string, Promise<{ name?: string; main?: string; scripts?: Record<string, unknown> } | null>>()

  for (const command of detected.commands) {
    const args = command.args ?? []
    if (command.source.toLowerCase().endsWith('.csproj') && command.executable === 'dotnet' && args[0] === 'run') {
      const project = command.source
      const profileName = args[args.indexOf('--launch-profile') + 1] && args.includes('--launch-profile') ? args[args.indexOf('--launch-profile') + 1] : undefined
      let cached = profileCache.get(project)
      if (!cached) { cached = readProfiles(root, project); profileCache.set(project, cached) }
      const profile = profileName ? (await cached)[profileName] : undefined
      const app = basename(project).replace(/\.csproj$/i, '')
      const appArgs = typeof profile?.commandLineArgs === 'string' ? splitCommandLine(profile.commandLineArgs) : []
      const programText = await readText(root, posix.join(posix.dirname(project), 'Program.cs'))
      const line = programText ? findEntryLine(programText) : null
      const entryPath = posix.join(posix.dirname(project), 'Program.cs')
      configs.push({
        id: `${project}#${profileName ?? 'project'}`,
        name: profileName ? `${app} (${profileName})` : app,
        app,
        group: profileName ? '.NET: launchSettings.json' : `.NET: projects in ${sln ?? 'this folder'}`,
        groupShort: profileName ? '.NET profile' : '.NET project',
        kind: 'net', source: project, cwd: command.cwd,
        ...(firstUrl(profile?.applicationUrl) ? { url: firstUrl(profile?.applicationUrl) } : {}),
        canDebug: true, canHot: true, custom: false,
        ...(line ? { entry: { path: entryPath, line } } : {}),
        command: 'dotnet', args: [...args.map(quote), ...(appArgs.length ? ['--', ...appArgs.map(quote)] : [])].join(' '),
        env: envOf(profile?.environmentVariables),
        project, profile: profileName, appArgs
      })
    } else if (command.source.toLowerCase().endsWith('package.json') && command.executable !== 'dotnet' && args[0] === 'run' && ['dev', 'start', 'serve', 'preview'].includes(args[1])) {
      const script = args[1]
      let cached = packageText.get(command.source)
      if (!cached) {
        cached = readText(root, command.source).then((text) => { try { return text ? JSON.parse(text) : null } catch { return null } })
        packageText.set(command.source, cached)
      }
      const pkg = await cached
      const dir = posix.dirname(command.source)
      const app = (typeof pkg?.name === 'string' && pkg.name) || (dir === '.' ? basename(root) : basename(dir))
      const scriptText = typeof pkg?.scripts?.[script] === 'string' ? (pkg?.scripts?.[script] as string) : ''
      const main = typeof pkg?.main === 'string' && /^[\w./-]+$/.test(pkg.main) && !pkg.main.includes('..') ? posix.join(dir, pkg.main) : undefined
      const url = guessScriptUrl(scriptText)
      configs.push({
        id: `${command.source}#${script}`, name: `${app}: ${script}`, app,
        group: 'Node: package.json scripts', groupShort: 'Node script',
        kind: 'node', source: command.source, cwd: command.cwd,
        ...(url ? { url } : {}), canDebug: true, canHot: false, custom: false,
        ...(main ? { entry: { path: main, line: 1 } } : {}),
        command: command.executable ?? 'npm', args: args.map(quote).join(' '), env: {},
        manager: command.executable, script, appArgs: []
      })
    }
  }

  for (const name of await composeFiles(root)) {
    const text = await readText(root, name)
    for (const service of text ? parseComposeServices(text) : []) {
      configs.push({
        id: `${name}#${service}`, name: `${service} (compose)`, app: service,
        group: `Docker Compose: ${name}`, groupShort: 'Compose service', kind: 'docker', source: name, cwd: '.',
        canDebug: false, canHot: false, custom: false,
        command: 'docker', args: `compose -f ${quote(name)} up ${service}`, env: {}, appArgs: []
      })
    }
  }

  for (const file of ['main.py', 'app.py', 'manage.py']) {
    if (await readText(root, file) === null) continue
    const args = file === 'manage.py' ? `${file} runserver` : file
    configs.push({
      id: `${file}#python`, name: `Python: ${file}`, app: file.replace(/\.py$/, ''),
      group: 'Python: scripts', groupShort: 'Python', kind: 'python', source: file, cwd: '.',
      canDebug: true, canHot: false, custom: false, entry: { path: file, line: 1 },
      command: process.platform === 'win32' ? 'python' : 'python3', args, env: {}, appArgs: [], pyFile: file
    })
  }
  return { configs, warnings }
}

async function composeFiles(root: string): Promise<string[]> {
  try {
    return (await readdir(root)).filter((name) => /^(?:docker-)?compose(?:\.[\w-]+)?\.ya?ml$/i.test(name)).sort().slice(0, 6)
  } catch { return [] }
}

function applyStored(base: ResolvedConfig | undefined, stored: StoredConfig): ResolvedConfig {
  const common = { name: stored.name, command: stored.command, args: stored.args, env: stored.env, cwd: stored.cwd, custom: true }
  if (base) return { ...base, ...common, ...(stored.url ? { url: stored.url } : {}), name: stored.name }
  return {
    id: stored.id, app: stored.name, group: 'Custom', groupShort: 'Custom', kind: 'custom', source: RUN_FILE,
    canDebug: false, canHot: false, ...common, ...(stored.url ? { url: stored.url } : {}), appArgs: []
  }
}

export async function listConfigs(folder: string): Promise<{ configs: ResolvedConfig[]; warnings: string[] }> {
  const { configs, warnings } = await detectConfigs(folder)
  const stored = await readStored(folder)
  if (stored.warning) warnings.push(stored.warning)
  const byId = new Map(configs.map((config) => [config.id, config]))
  const merged = [...configs]
  for (const item of stored.items) {
    const base = byId.get(item.id)
    const next = applyStored(base, item)
    if (base) merged[merged.indexOf(base)] = next
    else merged.push(next)
  }
  return { configs: merged, warnings }
}

export const publicConfig = (config: ResolvedConfig): RunConfig => {
  const { project: _project, profile: _profile, appArgs: _appArgs, manager: _manager, script: _script, pyFile: _pyFile, ...rest } = config
  return rest
}

export async function configList(folder: string, selected: string | null): Promise<RunConfigList> {
  const { configs, warnings } = await listConfigs(folder)
  const valid = selected && configs.some((config) => config.id === selected) ? selected : (configs[0]?.id ?? null)
  return { configs: configs.map(publicConfig), warnings, selected: valid }
}

/** Saves a configuration into .dawsha/run.json: an edit of a detected one is stored as an override under its id. */
export async function saveConfig(folder: string, input: CustomConfigInput): Promise<string> {
  const stored = await readStored(folder)
  const id = input.id ?? customId(input.name)
  const next = fromInput(input, id)
  await writeStored(folder, [...stored.items.filter((item) => item.id !== id), next])
  return id
}

export async function removeConfig(folder: string, id: string): Promise<void> {
  const stored = await readStored(folder)
  await writeStored(folder, stored.items.filter((item) => item.id !== id))
}


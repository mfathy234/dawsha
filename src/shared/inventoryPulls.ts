/**
 * Pure steps for the Pull requests card of the In this chat tab: the GitHub and Azure DevOps pull requests a
 * session opened, merged, closed or looked at. They are read from what the session ran and what came back:
 * a link in the command or its output (`gh pr create` prints one), `owner/repo#57` in gh's own messages,
 * the JSON `az repos pr create` prints, and the links a person pasted into a prompt. A bare `gh pr merge 57`
 * is matched to a pull request already listed with that number.
 */
import type { PullEntry, PullHost, PullState } from './chatInventory'
import { shellSegments } from './shellTouches'

export const INVENTORY_MAX_PULLS = 50

export interface PullRef {
  url: string
  host: PullHost
  repo: string
  number: number
}

export type PullAction = 'open' | 'merge' | 'close' | 'seen'

/** What a command or connector call does to pull requests, before its result says which ones. */
export interface PullCall {
  action: PullAction
  title: string
  /** `gh pr merge 57`: a number with no repository; it is matched to a listed pull request. */
  numbers: number[]
  /** Links and references in the command itself. */
  refs: PullRef[]
  at: number
  host?: PullHost
  /** Repository web URL, from explicit CLI flags or a verified git remote. */
  base?: string
  command?: string
  targets?: PullRef[]
  cwd?: string
  /** Several PR commands in one shell call (one create per repository): each settles against its own share of the output. */
  batch?: PullCall[]
}

const BARE_ID = /^\s*(\d+)\s*$/

/**
 * The output one command of a batch may read. Bare ids (`--query pullRequestId -o tsv`) are handed out in order
 * when there is exactly one per command; otherwise none are, since pairing them would be a guess. Links and JSON
 * name their own repository, so they stay for every command.
 */
export function pullBatchText(text: string, index: number, size: number): string {
  const lines = text.split(/\r?\n/)
  const ids = [...new Set(lines.flatMap(line => BARE_ID.exec(line)?.[1] ?? []))]
  const rest = lines.filter(line => !BARE_ID.test(line)).join('\n')
  return ids.length === size ? `${ids[index]}\n${rest}` : rest
}

/** `NAME=value` and `export NAME=value`; a value that cannot be read (`$x`, backticks, `$(...)`) comes back as null. */
export function shellAssignment(words: readonly string[]): readonly [string, string | null] | null {
  const word = words.length === 1 ? words[0] : words.length === 2 && words[0] === 'export' ? words[1] : ''
  const match = /^([A-Za-z_]\w*)=(.*)$/s.exec(word)
  if (!match) return null
  return [match[1], /[$\x60]/.test(match[2]) ? null : match[2]]
}

/** Replaces `$NAME` and `${NAME}` with values set earlier in the same command; unknown names stay as they are. */
export function expandShellVariables(word: string, vars: ReadonlyMap<string, string>): string {
  return word.replace(/\$\{([A-Za-z_]\w*)\}|\$([A-Za-z_]\w*)/g, (whole, braced?: string, bare?: string) => vars.get(braced ?? bare ?? '') ?? whole)
}

const LOOP_START = new Set(['for', 'while', 'until', 'select'])
const BLOCK_LEAD = new Set(['do', 'then', 'else', '{', '('])

/**
 * The plain variables a shell command line has set so far. A name set to something unreadable or unset is
 * forgotten, and inside a loop or subshell nothing is expanded, since the name may change on every pass.
 */
export class ShellVariables {
  private readonly vars = new Map<string, string>()
  private readonly changed = new Set<string>()
  private depth = 0

  /** Reads one command segment; call it for every segment, in order. */
  step(words: readonly string[]): void {
    let rest = words
    if (rest[0] && LOOP_START.has(rest[0])) {
      this.depth += 1
      if (rest[0] === 'for' && rest[1]) this.forget(rest[1])
      return
    }
    while (rest[0] && BLOCK_LEAD.has(rest[0])) rest = rest.slice(1)
    if (rest[0]?.startsWith('(') && !rest[0].startsWith('$(')) this.depth += 1
    if (rest[0] === 'done' || rest[0] === ')') {
      this.depth = Math.max(0, this.depth - 1)
      if (this.depth === 0) this.settle()
      return
    }
    const last = rest[rest.length - 1]
    const closes = this.depth > 0 && !!last && /\)$/.test(last) && !/\$\(/.test(rest.join(' '))
    if (rest[0] === 'unset') for (const name of rest.slice(1)) this.forget(name)
    const assignment = shellAssignment(rest)
    if (assignment && assignment[1] !== null && this.depth === 0) this.vars.set(assignment[0], assignment[1])
    else {
      const name = /^([A-Za-z_]\w*)=/.exec(rest[0] === 'export' ? rest[1] ?? '' : rest[0] ?? '')?.[1]
      if (name) this.forget(name)
    }
    if (closes) {
      this.depth -= 1
      if (this.depth === 0) this.settle()
    }
  }

  expand(word: string): string {
    return this.depth > 0 ? word : expandShellVariables(word, this.vars)
  }

  private forget(name: string): void {
    this.vars.delete(name)
    if (this.depth > 0) this.changed.add(name)
  }

  private settle(): void {
    for (const name of this.changed) this.vars.delete(name)
    this.changed.clear()
  }
}

const GITHUB = /https:\/\/github\.com\/([\w.-]+\/[\w.-]+)\/pull\/(\d+)/gi
const GH_REF = /\bpull request ([\w.-]+\/[\w.-]+)#(\d+)/gi
const AZURE = /https:\/\/(?:[^\s/@]+@)?dev\.azure\.com\/([^/\s"'<>]+)\/([^/\s"'<>]+)\/_git\/([^/\s"'<>?#]+)\/pullrequest\/(\d+)/gi
const VSTS = /https:\/\/([\w-]+)\.visualstudio\.com\/(?:DefaultCollection\/)?([^/\s"'<>]+)\/_git\/([^/\s"'<>?#]+)\/pullrequest\/(\d+)/gi
const decode = (part: string): string => {
  try {
    return decodeURIComponent(part)
  } catch {
    return part
  }
}

/** Every pull request a piece of text names, once each, in the order they appear. */
export function pullRefs(text: string): PullRef[] {
  const found = new Map<string, PullRef & { index: number }>()
  const add = (index: number, ref: PullRef): void => {
    if (ref.number > 0 && !found.has(ref.url.toLowerCase())) found.set(ref.url.toLowerCase(), { ...ref, index })
  }
  for (const m of text.matchAll(GITHUB)) add(m.index ?? 0, { url: `https://github.com/${m[1]}/pull/${m[2]}`, host: 'github', repo: m[1], number: Number(m[2]) })
  for (const m of text.matchAll(GH_REF)) add(m.index ?? 0, { url: `https://github.com/${m[1]}/pull/${m[2]}`, host: 'github', repo: m[1], number: Number(m[2]) })
  for (const m of text.matchAll(AZURE)) add(m.index ?? 0, { url: `https://dev.azure.com/${m[1]}/${m[2]}/_git/${m[3]}/pullrequest/${m[4]}`, host: 'azure', repo: `${decode(m[2])}/${decode(m[3])}`, number: Number(m[4]) })
  for (const m of text.matchAll(VSTS)) add(m.index ?? 0, { url: `https://${m[1]}.visualstudio.com/${m[2]}/_git/${m[3]}/pullrequest/${m[4]}`, host: 'azure', repo: `${decode(m[2])}/${decode(m[3])}`, number: Number(m[4]) })
  return [...found.values()].sort((a, b) => a.index - b.index).map(({ index: _index, ...ref }) => ref)
}

/** The pull request `az repos pr create|update|show` printed as JSON, or null. */
export function azurePullFromJson(text: string): PullRef | null {
  return outputPullRefs(text).find(ref => ref.host === 'azure') ?? null
}

const flag = (command: string, names: string): string => {
  const words = shellSegments(command, 'bash', '').find(part => /^(?:gh pr|az repos pr)\b/.test(part.words.join(' ')))?.words || []
  const aliases = names.split('|')
  const index = words.findIndex(word => aliases.some(name => word === name || word.startsWith(name + '=')))
  if (index < 0) return ''
  const equals = words[index].indexOf('=')
  return (equals >= 0 ? words[index].slice(equals + 1) : words[index + 1] || '').trim()
}

/** A shell command's effect on pull requests, or null when it has nothing to do with them. */
export function pullCommand(command: string, at: number, remote = ''): PullCall | null {
  command = command.replace(/\\\r?\n|\x60\r?\n/g, ' ')
  let gh = /\bgh\s+pr\s+(create|merge|close|view|checks|list|edit|review|ready|comment|diff|reopen)\b([^\n|&;]*)/i.exec(command)
  let az = /\baz\s+repos\s+pr\s+(create|update|show|list|policy|set-vote|reviewer|work-item)\b([^\n|&;]*)/i.exec(command)
  if (gh && az) {
    if (gh.index < az.index) az = null
    else gh = null
  }
  const refs = pullRefs(command)
  if (!gh && !az && refs.length === 0) return null
  const verb = (gh?.[1] ?? az?.[1] ?? '').toLowerCase()
  const status = flag(command, '--status').toLowerCase()
  const action: PullAction =
    verb === 'create' ? 'open'
    : verb === 'merge' || status === 'completed' ? 'merge'
    : verb === 'close' || status === 'abandoned' ? 'close'
    : 'seen'
  const numbers: number[] = []
  const ghNumber = gh ? /^\s+#?(\d+)\b/.exec(gh[2]) : null
  if (ghNumber) numbers.push(Number(ghNumber[1]))
  const azNumber = az ? /--id[ =]+(\d+)\b/.exec(az[2]) : null
  if (azNumber) numbers.push(Number(azNumber[1]))
  const host = gh ? 'github' : az ? 'azure' : undefined
  const base = commandRepository(command, host, remote)
  const positional = gh ? pullRefs(gh[2].trim().split(/\s/)[0]) : []
  const targets = [...positional, ...numbers.flatMap(number => refAt(base, number))]
  return { action, title: action === 'open' ? flag(command, '--title|-t') : '', numbers, refs, at, host, base, command, targets }
}

const MCP_PULL = /pull[_-]?request|(?:^|_)prs?(?:_|$)/i

const obj = (value: unknown): Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value) ? value as Record<string, unknown> : {}
const string = (value: unknown): string => typeof value === 'string' ? value : ''
const positive = (value: unknown): number => /^\d+$/.test(String(value)) && Number.isSafeInteger(Number(value)) && Number(value) > 0 ? Number(value) : 0
const segment = (value: string): string => encodeURIComponent(decode(value))
const literal = (value: string): string => /[$\x60{}]|%[A-Za-z_]\w*%/.test(value) ? '' : value

/** Only recognized repository remotes become link bases; credentials never leave this helper. */
export function pullRepository(remote: string): string {
  const gh = /^(?:git@github\.com:|https:\/\/(?:[^/@]+@)?github\.com\/|ssh:\/\/git@github\.com\/)([\w.-]+\/[\w.-]+?)(?:\.git)?\/?$/.exec(remote.trim())
  if (gh) return 'https://github.com/' + gh[1]
  const ssh = /^(?:git@ssh\.dev\.azure\.com:v3\/|ssh:\/\/git@ssh\.dev\.azure\.com\/v3\/)([^/]+)\/([^/]+)\/([^/]+)$/.exec(remote.trim())
  if (ssh) return 'https://dev.azure.com/' + ssh.slice(1).map(segment).join('/').replace(/\/([^/]+)$/, '/_git/$1')
  const azure = /^https:\/\/(?:[^/@]+@)?(dev\.azure\.com\/[^/]+|[\w-]+\.visualstudio\.com)\/(?:DefaultCollection\/)?([^/]+)\/_git\/([^/?#]+)\/?$/i.exec(remote.trim())
  return azure ? 'https://' + azure[1] + '/' + segment(azure[2]) + '/_git/' + segment(azure[3]) : ''
}

function commandRepository(command: string, host: PullHost | undefined, remote: string): string {
  const base = pullRepository(remote)
  if (host === 'github') {
    const raw = flag(command, '--repo|-R')
    const repo = literal(raw)
    if (raw && !repo) return ''
    return repo ? pullRepository(repo.startsWith('https://') ? repo : 'https://github.com/' + repo) : base.includes('github.com/') ? base : ''
  }
  if (host !== 'azure') return ''
  let known = /^(https:\/\/(?:dev\.azure\.com\/[^/]+|[\w-]+\.visualstudio\.com))\/([^/]+)\/_git\/([^/]+)$/i.exec(base)
  const raw = [flag(command, '--organization|--org'), flag(command, '--project|-p'), flag(command, '--repository|-r')]
  if (raw.some(value => value && !literal(value))) return ''
  const explicitOrg = raw[0].replace(/\/$/, '')
  if (explicitOrg && explicitOrg.toLowerCase() !== known?.[1].toLowerCase()) known = null
  const org = explicitOrg || known?.[1] || ''
  const project = raw[1] || known?.[2] || ''
  const sameProject = !raw[1] || decode(raw[1]).toLowerCase() === decode(known?.[2] || '').toLowerCase()
  const repo = raw[2] || (sameProject ? known?.[3] : '') || ''
  return project && repo ? pullRepository(org + '/' + segment(project) + '/_git/' + segment(repo)) : ''
}

function refAt(base: string | undefined, number: number): PullRef[] {
  if (!base || !positive(number)) return []
  return pullRefs(base + (base.includes('github.com/') ? '/pull/' : '/pullrequest/') + number)
}

/** Decode nested MCP content and Codex output envelopes without scanning reasoning records. */
export function pullText(value: unknown, depth = 0): string {
  if (depth > 8 || value === undefined || value === null) return ''
  if (typeof value === 'string') {
    try { return pullText(JSON.parse(value), depth + 1) } catch { return value }
  }
  if (Array.isArray(value)) return value.map(part => pullText(part, depth + 1)).join('\n')
  if (typeof value !== 'object') return String(value)
  return JSON.stringify(value) + '\n' + Object.values(value).filter(part => typeof part === 'string' || typeof part === 'object').map(part => pullText(part, depth + 1)).join('\n')
}

function jsonEnd(text: string, start: number): number {
  let depth = 0
  let quoted = false
  let escaped = false
  for (let i = start; i < text.length; i += 1) {
    const char = text[i]
    if (quoted) {
      if (escaped) escaped = false
      else if (char === '\\') escaped = true
      else if (char === '"') quoted = false
    } else if (char === '"') quoted = true
    else if (char === '{' || char === '[') depth += 1
    else if ((char === '}' || char === ']') && --depth === 0) return i + 1
  }
  return -1
}

function jsonValues(text: string): unknown[] {
  try { return [JSON.parse(text)] } catch { /* Shell output may surround the JSON with warnings. */ }
  const values: unknown[] = []
  const starts = /^[ \t]*[\[{]/gm
  let match: RegExpExecArray | null
  while ((match = starts.exec(text)) !== null) {
    const start = match.index + match[0].length - 1
    const end = jsonEnd(text, start)
    if (end < 0) break
    starts.lastIndex = end
    try { values.push(JSON.parse(text.slice(start, end))) } catch { /* Not JSON; skip the entire candidate. */ }
  }
  return values
}

function pullObjects(value: unknown, depth = 0): Record<string, unknown>[] {
  if (depth > 8) return []
  if (typeof value === 'string') return jsonValues(value).flatMap(part => pullObjects(part, depth + 1))
  if (Array.isArray(value)) return value.flatMap(part => pullObjects(part, depth + 1))
  const record = obj(value)
  return [record, ...Object.values(record).filter(part => typeof part === 'object' || typeof part === 'string' && /^[\s]*[\[{]/.test(part)).flatMap(part => pullObjects(part, depth + 1))]
}

function azureObjectBase(record: Record<string, unknown>): string {
  const repo = obj(record.repository)
  const web = pullRepository(string(repo.webUrl) || string(record.webUrl) || string(record.url))
  if (web) return web
  const api = /^(https:\/\/(?:dev\.azure\.com\/[^/]+|[\w-]+\.visualstudio\.com))(?:\/([^/]+))?\/_apis\/git\/repositories\//i.exec(string(record.url) || string(repo.url))
  const project = string(obj(repo.project).name) || string(obj(record.project).name) || api?.[2] || ''
  const name = string(repo.name)
  return api && project && name ? pullRepository(api[1] + '/' + segment(project) + '/_git/' + segment(name)) : ''
}

function idAlias(command: string): string {
  const query = flag(command, '--query')
  return /(?:^|[,{])\s*([\w]+)\s*:\s*pullRequestId\b/.exec(query)?.[1] || ''
}

/** All structured rows retain their own repository; ids and repositories are never paired across rows. */
export function outputPullRefs(text: string, call?: PullCall): PullRef[] {
  const found = [...pullRefs(text), ...structuredPullRefs(text, call)]
  if (call) for (const number of outputNumbers(text, call)) found.push(...refAt(call.base, number))
  return [...new Map(found.map(ref => [ref.url.toLowerCase(), ref])).values()]
}

function structuredPullRefs(text: string, call?: PullCall): PullRef[] {
  const found: PullRef[] = []
  const alias = idAlias(call?.command || '')
  for (const record of jsonValues(text).flatMap(value => pullObjects(value))) {
    const azureId = positive(record.pullRequestId) || (call?.host === 'azure' && alias ? positive(record[alias]) : 0)
    if (azureId) found.push(...refAt(azureObjectBase(record) || call?.base, azureId))
    const githubId = positive(record.number)
    if (githubId && call?.host === 'github') {
      const direct = pullRefs(string(record.url) || string(record.html_url)).filter(ref => ref.number === githubId)
      found.push(...(direct.length ? direct : refAt(call.base, githubId)))
    }
  }
  return [...new Map(found.map(ref => [ref.url.toLowerCase(), ref])).values()]
}

function outputNumbers(text: string, call: PullCall): number[] {
  const command = call.command || ''
  const query = flag(command, '--query')
  const numbers: number[] = []
  if (call.host === 'azure' && /^(?:\[\]\.)?pullRequestId$/.test(query)) {
    for (const match of text.matchAll(/^\s*(\d+)\s*$/gm)) numbers.push(Number(match[1]))
    for (const value of jsonValues(text)) if (Array.isArray(value)) numbers.push(...value.map(positive).filter(Boolean))
  }
  const rows = text.split(/\r?\n/)
  const header = rows.findIndex(row => /^(?:Id|PullRequestId|PR)\s{2,}/i.test(row.trim()))
  if (header >= 0 && /(?:-o|--output)[ =]+table\b/.test(command)) {
    for (const row of rows.slice(header + 1)) if (/^\d+\s{2,}/.test(row.trim())) numbers.push(Number(row.trim().split(/\s/)[0]))
  } else if (/\bgh\s+pr\s+list\b/.test(command) || call.host === 'azure' && /pullRequestId/.test(query) && /(?:-o|--output)[ =]+tsv\b/.test(command)) {
    const fields = query.replace(/^\[.*?\]\./, '').replace(/^[{[]|[}\]]$/g, '').split(',')
    const column = Math.max(0, fields.findIndex(field => /pullRequestId/.test(field)))
    for (const row of rows) {
      const cells = row.split('\t')
      if (cells.length > 1 && positive(cells[column])) numbers.push(Number(cells[column]))
    }
  }
  const alias = idAlias(command)
  if (alias) for (const record of jsonValues(text).flatMap(value => pullObjects(value))) if (positive(record[alias])) numbers.push(Number(record[alias]))
  return [...new Set(numbers)]
}

export interface PullObservation { ref: PullRef; action: PullAction; title: string; target: boolean }

function matchesContext(ref: PullRef, call: PullCall): boolean {
  if (call.host && ref.host !== call.host) return false
  if (call.base && !ref.url.toLowerCase().startsWith(call.base.toLowerCase() + '/')) return false
  if (call.host !== 'azure') return true
  const command = call.command || ''
  const org = literal(flag(command, '--organization|--org')).replace(/\/$/, '')
  const project = literal(flag(command, '--project|-p'))
  const repo = literal(flag(command, '--repository|-r'))
  if (org && !ref.url.toLowerCase().startsWith(org.toLowerCase() + '/')) return false
  const [refProject, refRepo] = ref.repo.split('/')
  return (!project || decode(project).toLowerCase() === refProject.toLowerCase()) && (!repo || decode(repo).toLowerCase() === refRepo.toLowerCase())
}

/** Command targets may change state; body links and other result references are only seen. */
export function pullObservations(call: PullCall, text: string, known: readonly PullRef[], strict = false): PullObservation[] {
  const structured = structuredPullRefs(text, call)
  const output = strict ? [...structured, ...outputNumbers(text, call).flatMap(number => refAt(call.base, number))] : outputPullRefs(text, call)
  const numbers = [...new Set([...call.numbers, ...outputNumbers(text, call)])]
  const targets = [...(call.targets || []), ...structured.filter(ref => matchesContext(ref, call) && (call.numbers.length === 0 || call.numbers.includes(ref.number)))]
  for (const number of numbers) {
    const needsRemote = call.cwd && !call.base && (call.host === 'github' || call.host === 'azure' && !literal(flag(call.command || '', '--organization|--org')))
    const scoped = needsRemote || strict && !call.base ? [] : known
    const matches = [...output, ...scoped].filter(ref => ref.number === number && matchesContext(ref, call))
    const unique = [...new Map(matches.map(ref => [ref.url.toLowerCase(), ref])).values()]
    if (unique.length === 1) targets.push(unique[0])
  }
  if (!strict && targets.length === 0 && numbers.length === 0 && structured.length === 0) {
    const success = pullRefs(text.split('\n').filter(line => /\b(?:Squashed and merged|Merged|Closed) pull request\b/i.test(line)).join('\n'))
    const own = (success.length ? success : output).filter(ref => matchesContext(ref, call))
    if (own.length === 1) targets.push(own[0])
  }
  const own = new Set(targets.map(ref => ref.url.toLowerCase()))
  const refs = [...new Map([...call.refs, ...outputPullRefs(text, call), ...targets].map(ref => [ref.url.toLowerCase(), ref])).values()]
  return refs.map(ref => ({ ref, action: own.has(ref.url.toLowerCase()) ? call.action : 'seen', title: own.has(ref.url.toLowerCase()) ? call.title : '', target: own.has(ref.url.toLowerCase()) }))
}

/** `strict`: the call shared its output with commands in other folders, so links in it were not taken as its own until a remote names its repository. */
export interface PullResolution { call: PullCall; text: string; failed: boolean; cwd: string; strict?: boolean }

/** Codex's textual shell envelope carries the exit status even when output is not JSON. */
export function pullOutputFailed(output: unknown): boolean {
  if (typeof output === 'string') {
    try {
      const parsed: unknown = JSON.parse(output)
      if (typeof parsed === 'object' && parsed !== null) return pullOutputFailed(parsed)
    } catch { /* Shell output uses a textual exit-code envelope. */ }
  }
  const record = obj(output)
  const code = record.exit_code ?? obj(record.metadata).exit_code
  if (record.isError === true || record.is_error === true || typeof code === 'number' && code !== 0) return true
  const text = typeof output === 'string' ? output : string(record.output)
  const exit = /(?:Process exited with code|Exit code:?)\s+(-?\d+)/i.exec(text)
  return exit !== null && Number(exit[1]) !== 0
}

/** A running shell result is provisional; its later write_stdin result settles the original PR call. */
export function pullOutputSession(output: unknown): string {
  if (typeof output === 'string') {
    try { return pullOutputSession(JSON.parse(output)) } catch { /* Text envelope below. */ }
  }
  const record = obj(output)
  if (record.exit_code !== undefined || obj(record.metadata).exit_code !== undefined) return ''
  const text = typeof output === 'string' ? output : string(record.output)
  return String(record.session_id ?? '') || /Process running with session ID\s+([\w-]+)/i.exec(text)?.[1] || ''
}

/** A connector call's effect on pull requests (the GitHub or Azure DevOps MCP servers), or null. */
export function pullConnectorCall(tool: string, input: unknown, at: number, server = ''): PullCall | null {
  if (!MCP_PULL.test(tool)) return null
  const lower = tool.toLowerCase()
  const record = typeof input === 'object' && input !== null ? (input as Record<string, unknown>) : {}
  const status = string(record.status ?? record.state).toLowerCase()
  const action: PullAction = /create/.test(lower) ? 'open' : /merge|complete/.test(lower) || status === 'completed' ? 'merge' : /close|abandon/.test(lower) || status === 'closed' || status === 'abandoned' ? 'close' : 'seen'
  const title = action === 'open' && typeof record.title === 'string' ? record.title.trim() : ''
  const number = [record.pullNumber, record.pull_number, record.pullRequestId, record.number].map(positive).find(Boolean)
  const base = record.owner && record.repo ? pullRepository('https://github.com/' + record.owner + '/' + record.repo) : ''
  const targets = number ? refAt(base, number) : []
  const host = base || /github/i.test(server) ? 'github' : /azure/i.test(server) || record.pullRequestId !== undefined ? 'azure' : undefined
  return { action, title, numbers: number === undefined ? [] : [number], refs: pullRefs(JSON.stringify(input ?? {})), at, base, targets, host }
}

/** A later step never undoes a merge or close; seeing it does not reopen it. */
function nextState(old: PullState | undefined, action: PullAction): PullState {
  if (action === 'merge') return 'merged'
  if (action === 'close') return old === 'merged' ? 'merged' : 'closed'
  if (action === 'open') return old === 'merged' || old === 'closed' ? old : 'opened'
  return old ?? 'seen'
}

/** The entry after the session acted on a pull request. A failed command only shows it was looked at. */
export function touchPull(entry: PullEntry | undefined, ref: PullRef, action: PullAction, title: string, at: number, failed: boolean): PullEntry {
  const step: PullAction = failed ? 'seen' : action
  return {
    key: ref.url.toLowerCase(),
    url: ref.url,
    host: ref.host,
    repo: ref.repo,
    number: ref.number,
    title: title || entry?.title || '',
    state: nextState(entry?.state, step),
    lastAt: Math.max(entry?.lastAt ?? 0, at)
  }
}

/** Only links to a pull request on GitHub or Azure DevOps are opened from the tab. */
export const isPullUrl = (url: string): boolean => pullRefs(url).length === 1 && pullRefs(url)[0].url === url

function mergeEntry(old: PullEntry | undefined, next: PullEntry): PullEntry {
  if (!old) return next
  const newer = next.lastAt > old.lastAt ? next : old
  return { ...newer, title: newer.title || old.title || next.title, state: newer.state === 'seen' ? (newer === next ? old : next).state : newer.state, lastAt: Math.max(old.lastAt, next.lastAt) }
}

/** The pull requests of several transcripts as one list: the same link merges, the newest state wins unless it only looked, newest first. */
export function mergePullLists(lists: readonly (readonly PullEntry[])[], max = INVENTORY_MAX_PULLS): PullEntry[] {
  const byKey = new Map<string, PullEntry>()
  for (const entry of lists.flat()) byKey.set(entry.key, mergeEntry(byKey.get(entry.key), entry))
  return [...byKey.values()].sort((a, b) => b.lastAt - a.lastAt).slice(0, max)
}

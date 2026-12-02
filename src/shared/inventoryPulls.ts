/**
 * Pure steps for the Pull requests card of the In this chat tab: the GitHub and Azure DevOps pull requests a
 * session opened, merged, closed or looked at. They are read from what the session ran and what came back:
 * a link in the command or its output (`gh pr create` prints one), `owner/repo#57` in gh's own messages,
 * the JSON `az repos pr create` prints, and the links a person pasted into a prompt. A bare `gh pr merge 57`
 * is matched to a pull request already listed with that number.
 */
import type { PullEntry, PullHost, PullState } from './chatInventory'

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
}

const GITHUB = /https:\/\/github\.com\/([\w.-]+\/[\w.-]+)\/pull\/(\d+)/gi
const GH_REF = /\bpull request ([\w.-]+\/[\w.-]+)#(\d+)/gi
const AZURE = /https:\/\/dev\.azure\.com\/([^/\s"'<>]+)\/([^/\s"'<>]+)\/_git\/([^/\s"'<>?#]+)\/pullrequest\/(\d+)/gi
const VSTS = /https:\/\/([\w-]+)\.visualstudio\.com\/(?:DefaultCollection\/)?([^/\s"'<>]+)\/_git\/([^/\s"'<>?#]+)\/pullrequest\/(\d+)/gi
/** `az repos pr` JSON: the id and the repository's web link, which the pull request's own link extends. */
const AZ_ID = /"pullRequestId"\s*:\s*(\d+)/
const AZ_REPO = /"webUrl"\s*:\s*"(https:\/\/(?:dev\.azure\.com|[\w-]+\.visualstudio\.com)\/[^"]+\/_git\/[^"/]+)"/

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
  const id = AZ_ID.exec(text)
  const repo = AZ_REPO.exec(text)
  if (!id || !repo) return null
  return pullRefs(`${repo[1]}/pullrequest/${id[1]}`)[0] ?? null
}

const flag = (command: string, names: string): string => {
  const match = new RegExp(`(?:^|\\s)(?:${names})(?:\\s+|=)(?:"((?:[^"\\\\]|\\\\.)*)"|'([^']*)'|(\\S+))`).exec(command)
  return (match?.[1] ?? match?.[2] ?? match?.[3] ?? '').replace(/\\"/g, '"').trim()
}

/** A shell command's effect on pull requests, or null when it has nothing to do with them. */
export function pullCommand(command: string, at: number): PullCall | null {
  const gh = /\bgh\s+pr\s+(create|merge|close|view|checks|edit|review|ready|comment|diff|reopen)\b([^\n|&;]*)/i.exec(command)
  const az = /\baz\s+repos\s+pr\s+(create|update|show|set-vote|reviewer|work-item)\b([^\n|&;]*)/i.exec(command)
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
  const azNumber = az ? /--id\s+(\d+)\b/.exec(az[2]) : null
  if (azNumber) numbers.push(Number(azNumber[1]))
  return { action, title: action === 'open' ? flag(command, '--title|-t') : '', numbers, refs, at }
}

const MCP_PULL = /pull[_-]?request|(?:^|_)prs?(?:_|$)/i

/** A connector call's effect on pull requests (the GitHub or Azure DevOps MCP servers), or null. */
export function pullConnectorCall(tool: string, input: unknown, at: number): PullCall | null {
  if (!MCP_PULL.test(tool)) return null
  const lower = tool.toLowerCase()
  const action: PullAction = /create/.test(lower) ? 'open' : /merge|complete/.test(lower) ? 'merge' : /close|abandon/.test(lower) ? 'close' : 'seen'
  const record = typeof input === 'object' && input !== null ? (input as Record<string, unknown>) : {}
  const title = action === 'open' && typeof record.title === 'string' ? record.title.trim() : ''
  const number = [record.pullNumber, record.pull_number, record.pullRequestId, record.number].find((value) => typeof value === 'number' && value > 0) as number | undefined
  return { action, title, numbers: number === undefined ? [] : [number], refs: pullRefs(JSON.stringify(input ?? {})), at }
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

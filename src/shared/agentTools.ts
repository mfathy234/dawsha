import { claudeConflict, claudeInstallKind, npmInstallCommand, type ClaudeInstall, type InstallKind } from './claudeInstalls'
import type { AgentKind } from './types'

export type { InstallKind }
export type ToolState = 'missing' | 'update' | 'current' | 'unknown'

export interface ToolReport {
  agent: AgentKind
  installed: string | null
  present: boolean
  latest: string | null
  latestFailed: boolean
  installKind: InstallKind | null
  /** Every Claude Code install found, in the order a terminal would reach them (Claude only). */
  installs?: ClaudeInstall[]
  /** npm's own global prefix, to aim `npm install -g` at the prefix that owns an existing install. */
  defaultNpmPrefix?: string | null
  platform?: string
  /** Antigravity only: where agy was found, and whether a terminal would find it on PATH. */
  agyPath?: string | null
  onPath?: boolean
  /** Antigravity only: true or false from `agy login --status`; null when it could not be asked. */
  signedIn?: boolean | null
}

export interface NodeInfo {
  node: string | null
  npm: string | null
}

export interface AgentsReport {
  tools: ToolReport[]
  node: NodeInfo
  checkedAt: number
}

export interface ToolCommand {
  action: 'install' | 'update'
  text: string
  needsNode: boolean
  /** Set when Dawsha must not run anything for this tool; the text says why. */
  blocked?: string
}

export const MIN_NODE_MAJOR = 20
export const NODE_DOWNLOAD_URL = 'https://nodejs.org/en/download'
export const NODE_NOTE = `Needs Node.js ${MIN_NODE_MAJOR}+ - install from nodejs.org`

export type NpmAgent = Exclude<AgentKind, 'agy'>

export const NPM_PACKAGES: Record<NpmAgent, string> = {
  claude: '@anthropic-ai/claude-code',
  codex: '@openai/codex',
}

export const TOOL_NAMES: Record<AgentKind, string> = {
  claude: 'Claude Code',
  codex: 'Codex CLI',
  agy: 'Antigravity CLI',
}

export const CLAUDE_NATIVE_INSTALL = 'irm https://claude.ai/install.ps1 | iex'

const SEMVER = /(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)/

const PREFERRED: Record<AgentKind, RegExp> = {
  claude: /^\s*(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)\s*\(Claude Code\)/m,
  codex: /codex(?:-cli)?\s+v?(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)/i,
  agy: /(\d+\.\d+\.\d+)/,
}

export function parseVersion(agent: AgentKind, output: string): string | null {
  const preferred = PREFERRED[agent].exec(output)
  if (preferred) return preferred[1]
  return SEMVER.exec(output)?.[1] ?? null
}

export function parseNodeVersion(output: string): string | null {
  return /v?(\d+\.\d+\.\d+)/.exec(output)?.[1] ?? null
}

function parts(version: string): number[] {
  return version.split('-')[0].split('.').map((part) => Number.parseInt(part, 10) || 0)
}

export function compareSemver(a: string, b: string): number {
  const left = parts(a)
  const right = parts(b)
  for (let i = 0; i < Math.max(left.length, right.length); i += 1) {
    const diff = (left[i] ?? 0) - (right[i] ?? 0)
    if (diff !== 0) return diff < 0 ? -1 : 1
  }
  const preA = a.includes('-')
  const preB = b.includes('-')
  if (preA === preB) return 0
  return preA ? -1 : 1
}

export function toolState(tool: ToolReport): ToolState {
  if (!tool.present) return 'missing'
  if (tool.installed === null || tool.latest === null) return 'unknown'
  return compareSemver(tool.installed, tool.latest) < 0 ? 'update' : 'current'
}

export { claudeInstallKind }

export const CLAUDE_NATIVE_INSTALL_UNIX = 'curl -fsSL https://claude.ai/install.sh | bash'

export const claudeNativeInstall = (platform: string | undefined): string =>
  platform === 'darwin' || platform === 'linux' ? CLAUDE_NATIVE_INSTALL_UNIX : CLAUDE_NATIVE_INSTALL

export const claudeNativeLocation = (platform: string | undefined): string =>
  platform === 'darwin' || platform === 'linux' ? '~/.local/bin/claude' : '%USERPROFILE%\\.local\\bin\\claude.exe'

export const AGY_DOWNLOAD_URL = 'https://antigravity.google/'

export type AgyState = 'ready' | 'off-path' | 'signin' | 'missing'

/** Where Antigravity stands: not installed, installed but off PATH, installed but signed out, or ready. */
export function agyState(tool: ToolReport): AgyState {
  if (!tool.present) return 'missing'
  if (tool.signedIn === false) return 'signin'
  return tool.onPath === false ? 'off-path' : 'ready'
}

export const AGY_STATE_LABELS: Record<AgyState, string> = { ready: 'Ready', 'off-path': 'Found, not on PATH', signin: 'Sign in needed', missing: 'Not installed' }

function agyCommand(tool: ToolReport): ToolCommand {
  if (!tool.present) return { action: 'install', text: '', needsNode: false, blocked: `Install Antigravity from ${AGY_DOWNLOAD_URL}, then check again.` }
  if (agyState(tool) === 'signin') return { action: 'update', text: '', needsNode: false, blocked: 'Sign in: run agy login in a terminal, then check again.' }
  if (tool.onPath === false) return { action: 'update', text: '', needsNode: false, blocked: `Found at ${tool.agyPath ?? 'its install folder'}, not on PATH. Run that file with install to add it.` }
  return { action: 'update', text: 'agy update', needsNode: false }
}

export function toolCommand(tool: ToolReport): ToolCommand {
  if (tool.agent === 'agy') return agyCommand(tool)
  const action = tool.present ? 'update' : 'install'
  const pkg = NPM_PACKAGES[tool.agent]
  const npm = `npm install -g ${pkg}@latest`
  if (tool.agent !== 'claude') return { action, text: npm, needsNode: true }
  // The native installer only ever runs when no Claude Code exists anywhere on this machine.
  if (!tool.present) return { action, text: claudeNativeInstall(tool.platform), needsNode: false }
  const conflict = claudeConflict(tool.installs)
  if (conflict) return { action, text: '', needsNode: false, blocked: conflict.title }
  const active = tool.installs?.[0]
  if (tool.installKind === 'npm' && !active?.legacyLocal) {
    return { action, text: npmInstallCommand(pkg, active?.npmPrefix ?? null, tool.defaultNpmPrefix ?? null), needsNode: true }
  }
  return { action, text: 'claude update', needsNode: false }
}

export function nodeProblem(info: NodeInfo): string | null {
  if (info.node === null || info.npm === null) return NODE_NOTE
  const major = Number.parseInt(info.node.split('.')[0], 10)
  return Number.isFinite(major) && major >= MIN_NODE_MAJOR ? null : NODE_NOTE
}

export function sourceLine(tool: ToolReport): string {
  if (tool.agent === 'agy') return tool.agyPath ? tool.agyPath : AGY_DOWNLOAD_URL
  if (tool.agent !== 'claude') return `npm ${NPM_PACKAGES[tool.agent]}`
  if (tool.installKind === 'npm') return `npm ${NPM_PACKAGES.claude}`
  return tool.present ? 'native installer · claude update' : 'native installer'
}

export function joinCommands(commands: string[], shellFile: string): string {
  const name = shellFile.replace(/^.*[\\/]/, '').toLowerCase()
  return commands.join(name === 'cmd.exe' || name === 'cmd' ? ' & ' : '; ')
}

export interface TaskPlan {
  label: string
  agents: AgentKind[]
  commands: string[]
}

export function planFor(tools: ToolReport[], selection: AgentKind[] | 'updates'): TaskPlan | null {
  const wanted =
    selection === 'updates' ? tools.filter((t) => toolState(t) === 'update') : tools.filter((t) => selection.includes(t.agent))
  // A tool with two installs is never touched automatically.
  const chosen = wanted.filter((t) => !toolCommand(t).blocked)
  if (chosen.length === 0) return null
  const commands = chosen.map((t) => toolCommand(t))
  const label = chosen.length === 1 ? `${commands[0].action} ${chosen[0].agent}` : 'update all'
  return { label, agents: chosen.map((t) => t.agent), commands: commands.map((c) => c.text) }
}

export interface TaskOutcome {
  ok: boolean
  text: string
}

export function taskOutcome(before: ToolReport, after: ToolReport | undefined, exitCode: number): TaskOutcome {
  const name = TOOL_NAMES[before.agent]
  const version = after?.installed ?? null
  if (after?.present && version !== null) {
    if (!before.present) return { ok: true, text: `${name} ${version} installed.` }
    if (before.installed !== version) return { ok: true, text: `${name} updated to ${version}.` }
    if (exitCode === 0) return { ok: true, text: `${name} is already at ${version}.` }
  }
  const verb = before.present ? 'updated' : 'installed'
  return { ok: false, text: `${name} was not ${verb} (exit code ${exitCode}). The output is in the tab.` }
}

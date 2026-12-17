import { readFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { agyAccount, claudeAccount, codexAccount, NO_ACCOUNT, type AgentAccount, type AgentAccounts } from '../shared/agentAccounts'
import { codexHome } from './agentLaunch'
import { agyHome } from './agyInstall'
import { claudeHome } from './paths'

const CACHE_MS = 60_000

async function readJson(path: string): Promise<unknown> {
  try {
    return JSON.parse(await readFile(path, 'utf8'))
  } catch {
    return null
  }
}

async function safe(read: () => Promise<AgentAccount>): Promise<AgentAccount> {
  try {
    return await read()
  } catch {
    return NO_ACCOUNT
  }
}

function claudeConfigPaths(): string[] {
  const configDir = process.env.DAWSHA_CLAUDE_HOME ? undefined : process.env.CLAUDE_CONFIG_DIR
  const home = claudeHome()
  return [
    ...(configDir ? [join(configDir, '.claude.json')] : []),
    join(dirname(home), '.claude.json'),
    join(home, '.claude.json')
  ]
}

export async function readClaudeAccount(): Promise<AgentAccount> {
  for (const path of claudeConfigPaths()) {
    const account = claudeAccount(await readJson(path))
    if (account.kind !== 'none') return account
  }
  return NO_ACCOUNT
}

export async function readAgentAccounts(): Promise<AgentAccounts> {
  const [claude, codex, agy] = await Promise.all([
    safe(readClaudeAccount),
    safe(async () => codexAccount(await readJson(join(codexHome(), 'auth.json')))),
    safe(async () => agyAccount(await readJson(join(dirname(agyHome()), 'google_accounts.json'))))
  ])
  return { claude, codex, agy }
}

export function createAgentAccountsReader(read: () => Promise<AgentAccounts> = readAgentAccounts, now: () => number = Date.now): (fresh?: boolean) => Promise<AgentAccounts> {
  let cached: { at: number; value: AgentAccounts } | null = null
  return async (fresh = false) => {
    if (!fresh && cached && now() - cached.at < CACHE_MS) return cached.value
    const value = await read()
    cached = { at: now(), value }
    return value
  }
}

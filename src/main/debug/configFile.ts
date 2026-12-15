import { mkdir, open, readFile, rename, rm } from 'node:fs/promises'
import { join } from 'node:path'
import { randomUUID } from 'node:crypto'
import type { CustomConfigInput } from '../../shared/debug'
import { parseRunJson } from '../runCommands/discovery'
import { runPath } from '../runCommands/paths'

export const RUN_FILE = '.dawsha/run.json'
const MAX_BYTES = 256 * 1024
const MAX_ENTRIES = 100

export interface StoredConfig {
  /** Present when the entry overrides a detected configuration, or once saved. */
  id: string
  name: string
  command: string
  args: string
  cwd: string
  env: Record<string, string>
  url?: string
}

const text = (value: unknown, max: number): value is string => typeof value === 'string' && value.length <= max && !value.includes('\0')

function clean(value: unknown): StoredConfig | null {
  if (!value || typeof value !== 'object') return null
  const item = value as Record<string, unknown>
  if (!text(item.id, 512) || !item.id || !text(item.name, 200) || !item.name || !text(item.command, 8192) || !text(item.args, 8192)) return null
  const cwd = typeof item.cwd === 'string' && item.cwd ? item.cwd : '.'
  if (!text(cwd, 2048) || /^(?:[a-z]:|[\\/])/i.test(cwd) || cwd.split(/[\\/]/).some((part) => part === '..' || part.toLowerCase() === '.git')) return null
  const env: Record<string, string> = {}
  if (item.env && typeof item.env === 'object' && !Array.isArray(item.env)) {
    for (const [key, entry] of Object.entries(item.env).slice(0, 100)) {
      if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(key) && text(entry, 4096)) env[key] = entry
    }
  }
  const url = typeof item.url === 'string' && text(item.url, 2048) && /^https?:\/\//i.test(item.url) ? item.url : undefined
  return { id: item.id, name: item.name, command: item.command, args: item.args, cwd, env, ...(url ? { url } : {}) }
}

export function parseStored(source: string): StoredConfig[] {
  const json = parseRunJson(source) as { configurations?: unknown }
  if (!json || !Array.isArray(json.configurations)) return []
  return json.configurations.slice(0, MAX_ENTRIES).flatMap((entry) => { const value = clean(entry); return value ? [value] : [] })
}

/** The committed run.json of a checkout; a missing or unreadable file is an empty list. */
export async function readStored(folder: string): Promise<{ items: StoredConfig[]; warning?: string }> {
  let file: string
  try { file = await runPath(folder, RUN_FILE) } catch { return { items: [] } }
  try {
    const handle = await open(file, 'r')
    try {
      if ((await handle.stat()).size > MAX_BYTES) return { items: [], warning: '.dawsha/run.json is too large and was ignored.' }
    } finally { await handle.close() }
    return { items: parseStored(await readFile(file, 'utf8')) }
  } catch {
    return { items: [], warning: '.dawsha/run.json could not be read.' }
  }
}

export async function writeStored(folder: string, items: StoredConfig[]): Promise<void> {
  const dir = join(folder, '.dawsha')
  await mkdir(dir, { recursive: true })
  await runPath(folder, '.dawsha', true)
  const target = join(dir, 'run.json')
  const temp = join(dir, `.run.${randomUUID().slice(0, 8)}.tmp`)
  try {
    const body = JSON.stringify({ configurations: items.slice(0, MAX_ENTRIES) }, null, 2) + '\n'
    const handle = await open(temp, 'w')
    try { await handle.writeFile(body); await handle.sync() } finally { await handle.close() }
    await rename(temp, target)
  } catch (error) {
    await rm(temp, { force: true })
    throw error
  }
}

export function fromInput(input: CustomConfigInput, id: string): StoredConfig {
  const value = clean({ id, name: input.name.trim(), command: input.command.trim(), args: input.args.trim(), cwd: input.cwd.trim() || '.', env: input.env, url: input.url?.trim() || undefined })
  if (!value) throw new Error('Name, command, working folder or environment is invalid.')
  if (!value.name) throw new Error('Give the configuration a name.')
  return value
}

export const customId = (name: string): string => `custom#${name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 40) || 'config'}-${randomUUID().slice(0, 6)}`

import { execFile } from 'node:child_process'
import { agyLimitWindows, parseAgyUsage } from '../shared/agySession'
import type { AgentLimitEntry } from '../shared/agentLimits'
import { locateAgy } from './agyInstall'

const CACHE_MS = 60_000
const RUN_MS = 10_000
const MAX_BUFFER = 256 * 1024

function run(file: string): Promise<string | null> {
  return new Promise((resolve) => {
    try {
      execFile(file, ['usage'], { timeout: RUN_MS, windowsHide: true, maxBuffer: MAX_BUFFER }, (error, stdout) => resolve(error ? null : stdout))
    } catch {
      resolve(null)
    }
  })
}

/** Antigravity's quota from `agy usage`; null when agy is missing, signed out or prints nothing readable, so no ring is shown. */
export async function readAgyLimits(now: () => number = Date.now): Promise<AgentLimitEntry | null> {
  const found = locateAgy()
  if (!found) return null
  const output = await run(found.file)
  const windows = output ? agyLimitWindows(parseAgyUsage(output)) : []
  return windows.length > 0 ? { windows, at: now() } : null
}

export function createAgyLimitsReader(read: () => Promise<AgentLimitEntry | null> = readAgyLimits, now: () => number = Date.now): () => Promise<AgentLimitEntry | null> {
  let cached: { at: number; value: AgentLimitEntry | null } | null = null
  return async () => {
    if (cached && now() - cached.at < CACHE_MS) return cached.value
    const value = await read()
    cached = { at: now(), value }
    return value
  }
}

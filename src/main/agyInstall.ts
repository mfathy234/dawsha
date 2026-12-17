import { homedir } from 'node:os'
import { join } from 'node:path'
import { resolveExecutable } from './executables'

let pathOverride = ''

/** The path the owner typed in Settings > Agents; empty falls back to the usual places. */
export function setAgyPathOverride(path: string | undefined): void {
  pathOverride = typeof path === 'string' ? path.trim() : ''
}

export const agyPathOverride = (): string => pathOverride

export const agyCommand = (platform = process.platform): string => process.env.DAWSHA_AGY_COMMAND || (platform === 'win32' ? 'agy.exe' : 'agy')

/** Where the Antigravity installer puts agy: it does not add the folder to PATH. */
export function agyFallbackDirs(platform = process.platform, env: NodeJS.ProcessEnv = process.env, home = homedir()): string[] {
  if (platform === 'win32') return [join(env.LOCALAPPDATA ?? join(home, 'AppData', 'Local'), 'agy', 'bin')]
  return [join(home, '.local', 'bin'), join(home, '.agy', 'bin')]
}

export type AgyLocation = { file: string; source: 'env' | 'setting' | 'path' | 'install' }

/** The agy program: the environment override, the Settings path, PATH, then the installer's folder. */
export function locateAgy(platform = process.platform, env: NodeJS.ProcessEnv = process.env): AgyLocation | null {
  if (env.DAWSHA_AGY_COMMAND) {
    const file = resolveExecutable(env.DAWSHA_AGY_COMMAND, [], platform)
    return file ? { file, source: 'env' } : null
  }
  if (pathOverride !== '') {
    const file = resolveExecutable(pathOverride, [], platform)
    if (file) return { file, source: 'setting' }
  }
  const name = platform === 'win32' ? 'agy.exe' : 'agy'
  const onPath = resolveExecutable(name, [], platform)
  if (onPath) return { file: onPath, source: 'path' }
  const found = resolveExecutable(name, agyFallbackDirs(platform, env), platform)
  return found ? { file: found, source: 'install' } : null
}

export const agyHome = (): string => process.env.DAWSHA_AGY_HOME ?? join(process.env.USERPROFILE ?? homedir(), '.gemini', 'antigravity-cli')

import { dirname, isAbsolute } from 'node:path'
import { resolveExecutable } from './executables'

const windows = process.platform === 'win32'

/** Docker is pinned to the local engine so a stray DOCKER_HOST can never point Dawsha at a remote machine. */
export const dockerHost = windows ? 'npipe:////./pipe/docker_engine' : 'unix:///var/run/docker.sock'

export function dockerEnv(): NodeJS.ProcessEnv {
  const env: NodeJS.ProcessEnv = { ...process.env, LC_ALL: 'C' }
  for (const key of Object.keys(env)) if (/^DOCKER_/i.test(key)) delete env[key]
  return env
}

export function dockerExecutable(): string | null {
  const found = resolveExecutable(windows ? 'docker.exe' : 'docker', windows ? [] : ['/usr/local/bin', '/opt/homebrew/bin'])
  return found && isAbsolute(found) ? found : null
}

export const dockerCwd = (): string => dirname(process.execPath)

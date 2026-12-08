import { existsSync } from 'node:fs'
import { dirname, join } from 'node:path'

/** The dawsha command the installer shipped, so an agent can run it even when it is not on PATH. Null in a dev run, where there is none. */
export function cliLauncherPath(platform: NodeJS.Platform = process.platform, execPath: string = process.execPath, resources: string = process.resourcesPath ?? ''): string | null {
  const file = platform === 'win32' ? join(dirname(execPath), 'dawsha.cmd') : join(resources, 'dawsha')
  return existsSync(file) ? file : null
}

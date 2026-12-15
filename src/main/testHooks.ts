import { app } from 'electron'

/** The value of an environment variable that only test runs use; a packaged app ignores it, so it cannot redirect what the app runs. */
export function testHook(name: string): string | undefined {
  if (app?.isPackaged) return undefined
  return process.env[name]
}

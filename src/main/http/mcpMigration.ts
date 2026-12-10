import { existsSync, writeFileSync } from 'node:fs'
import { removeLegacyHttpMcp } from './mcpRegistration'

export async function migrateLegacyHttpMcp(marker: string): Promise<void> {
  if (existsSync(marker)) return
  try {
    const result = await removeLegacyHttpMcp()
    if (result.failed.length > 0) return console.warn('The earlier dawsha-http agent entry could not be removed:', result.failed.join('; '))
    writeFileSync(marker, new Date().toISOString(), 'utf8')
  } catch (error) {
    console.warn('The earlier dawsha-http agent entry could not be removed:', (error as Error).message)
  }
}

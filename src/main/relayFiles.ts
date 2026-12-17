import { mkdir, readdir, rm, stat, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { RELAY_FILE_KEEP, RELAY_FILE_MAX_BYTES, parseRelayTextRequest, relayFileName, staleRelayFiles, type RelayTextResult } from '../shared/relayFiles'

async function prune(dir: string): Promise<void> {
  const names = await readdir(dir)
  const files = await Promise.all(names.map(async (name) => {
    try {
      return { name, modifiedAt: (await stat(join(dir, name))).mtimeMs }
    } catch {
      return null
    }
  }))
  const known = files.filter((file): file is { name: string; modifiedAt: number } => file !== null)
  await Promise.all(staleRelayFiles(known, RELAY_FILE_KEEP).map((name) => rm(join(dir, name), { force: true })))
}

/** Saves the text an agent joining a relay is told to read, under `root/<relay id>/`; the renderer never names a path. */
export async function writeRelayText(root: string, value: unknown, now: Date = new Date()): Promise<RelayTextResult> {
  const request = parseRelayTextRequest(value)
  if (!request) return { status: 'error', message: 'The relay text request was not valid.' }
  if (Buffer.byteLength(request.text, 'utf8') > RELAY_FILE_MAX_BYTES) return { status: 'error', message: 'The conversation is too large to hand over.' }
  try {
    const dir = join(root, request.relayId)
    await mkdir(dir, { recursive: true })
    const path = join(dir, relayFileName(request.agent, request.kind, now))
    await writeFile(path, request.text, 'utf8')
    await prune(dir).catch(() => undefined)
    return { status: 'saved', path }
  } catch (error) {
    return { status: 'error', message: error instanceof Error ? error.message : 'Could not save the relay text.' }
  }
}

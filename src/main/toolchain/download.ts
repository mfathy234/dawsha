import { createHash } from 'node:crypto'
import { mkdir, open, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { extractArchive } from './archive'
import type { Artifact } from './manifest'
import { clearQuarantine, type XattrExec } from './quarantine'

export type Fetcher = (url: string, signal: AbortSignal) => Promise<{ status: number; size: number | null; chunks: AsyncIterable<Uint8Array> }>

export const defaultFetcher: Fetcher = async (url, signal) => {
  if (url.startsWith('file:')) {
    const bytes = await readFile(fileURLToPath(url))
    return { status: 200, size: bytes.length, chunks: (async function* () { yield bytes })() }
  }
  if (!url.startsWith('https://')) throw new Error('Downloads must use https.')
  const response = await fetch(url, { signal, redirect: 'follow' })
  const length = Number(response.headers.get('content-length'))
  if (!response.body) return { status: response.status, size: null, chunks: (async function* () { /* empty */ })() }
  return { status: response.status, size: Number.isFinite(length) && length > 0 ? length : null, chunks: response.body as unknown as AsyncIterable<Uint8Array> }
}

export class DownloadError extends Error {}

/** Downloads to `file`, hashing as it goes; a wrong size or sum deletes the file and throws. */
export async function downloadVerified(artifact: Artifact, file: string, options: { fetcher?: Fetcher; signal: AbortSignal; onProgress(percent: number): void }): Promise<void> {
  const fetcher = options.fetcher ?? defaultFetcher
  await mkdir(dirname(file), { recursive: true })
  const response = await fetcher(artifact.url, options.signal)
  if (response.status !== 200) throw new DownloadError(`The download server answered ${response.status}.`)
  const hash = createHash('sha256')
  const handle = await open(file, 'w')
  let received = 0
  try {
    for await (const chunk of response.chunks) {
      if (options.signal.aborted) throw new DownloadError('Cancelled.')
      received += chunk.length
      if (received > artifact.size * 1.1 + 4096) throw new DownloadError('The download is larger than expected.')
      hash.update(chunk)
      await handle.write(chunk)
      options.onProgress(Math.min(99, Math.round((received / artifact.size) * 100)))
    }
  } catch (error) {
    await handle.close()
    await rm(file, { force: true })
    throw error
  }
  await handle.close()
  if (received !== artifact.size || hash.digest('hex') !== artifact.sha256) {
    await rm(file, { force: true })
    throw new DownloadError('The download did not match its checksum and was discarded.')
  }
}

export const MARKER = '.installed'

/** Downloads, verifies, then extracts into `<final>.partial` and renames it into place. Nothing is extracted before the checksum passes. */
export async function installArtifact(artifact: Artifact, finalDir: string, options: { fetcher?: Fetcher; signal: AbortSignal; platform?: NodeJS.Platform; xattr?: XattrExec; onProgress(percent: number, state: 'downloading' | 'verifying'): void }): Promise<void> {
  const staging = `${finalDir}.partial`
  const archive = `${finalDir}.download`
  await rm(staging, { recursive: true, force: true })
  try {
    await downloadVerified(artifact, archive, { fetcher: options.fetcher, signal: options.signal, onProgress: (percent) => options.onProgress(percent, 'downloading') })
    options.onProgress(99, 'verifying')
    await mkdir(staging, { recursive: true })
    const files = await extractArchive(archive, staging, { kind: artifact.kind, root: artifact.root })
    if (!files) throw new DownloadError('The download held no files.')
    await clearQuarantine(staging, options.platform, options.xattr)
    await writeFile(join(staging, MARKER), JSON.stringify({ sha256: artifact.sha256, at: Date.now() }))
    await rm(finalDir, { recursive: true, force: true })
    await rename(staging, finalDir)
  } finally {
    await rm(archive, { force: true })
    await rm(staging, { recursive: true, force: true })
  }
}

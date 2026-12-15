import { readdir, readFile } from 'node:fs/promises'
import { join, relative } from 'node:path'
import type { SourceSpot } from '../../shared/profilerIpc'

const SKIP = new Set(['bin', 'obj', 'node_modules', '.git', '.vs', 'packages', 'dist', 'out'])
const MAX_FILES = 4000
const MAX_FILE_BYTES = 1024 * 1024

/** `Module!Ns.Class.Method(args)` becomes the class and method to look for, or null for frames that are not managed methods. */
export function frameTarget(frame: string): { type: string; method: string } | null {
  const plain = frame.replace(/^[^!\s]+!/, '').replace(/\(.*$/, '').replace(/\[.*?\]/g, '').trim()
  const parts = plain.split('.').filter(Boolean)
  if (parts.length < 2) return null
  const method = parts[parts.length - 1].replace(/<.*$/, '')
  const type = parts[parts.length - 2].replace(/`\d+$/, '').replace(/<.*$/, '')
  return /^[A-Za-z_][\w]*$/.test(method) && /^[A-Za-z_][\w]*$/.test(type) ? { type, method } : null
}

async function* walk(root: string, state = { files: 0 }): AsyncGenerator<string> {
  let entries
  try { entries = await readdir(root, { withFileTypes: true }) } catch { return }
  for (const entry of entries) {
    if (state.files >= MAX_FILES) return
    if (entry.isDirectory()) {
      if (!SKIP.has(entry.name)) yield* walk(join(root, entry.name), state)
    } else if (entry.name.endsWith('.cs')) {
      state.files += 1
      yield join(root, entry.name)
    }
  }
}

/** Finds the C# file and line of a profiled method by name. Looks only inside the project folder and gives up quietly. */
export async function resolveSource(folder: string, frame: string): Promise<SourceSpot | null> {
  const target = frameTarget(frame)
  if (!target) return null
  const typePattern = new RegExp(`\\b(?:class|record|struct|interface)\\s+${target.type}\\b`)
  const methodPattern = new RegExp(`\\b${target.method}\\s*(?:<[^>]*>)?\\s*\\(`)
  for await (const file of walk(folder)) {
    let text: string
    try { text = await readFile(file, 'utf8') } catch { continue }
    if (text.length > MAX_FILE_BYTES || !typePattern.test(text)) continue
    const lines = text.split(/\r?\n/)
    const typeLine = lines.findIndex((line) => typePattern.test(line))
    for (let i = typeLine; i < lines.length; i++) {
      if (methodPattern.test(lines[i]) && !/^\s*(\/\/|\*)/.test(lines[i])) return { path: relative(folder, file).replace(/\\/g, '/'), line: i + 1 }
    }
    return { path: relative(folder, file).replace(/\\/g, '/'), line: typeLine + 1 }
  }
  return null
}

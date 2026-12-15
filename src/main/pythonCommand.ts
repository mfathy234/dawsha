import { access, constants } from 'node:fs/promises'
import { delimiter, join } from 'node:path'

export type PythonLookup = (name: string) => Promise<boolean>

export interface PythonOptions {
  platform?: NodeJS.Platform
  lookup?: PythonLookup
}

const onPath: PythonLookup = async (name) => {
  const extensions = process.platform === 'win32' ? (process.env.PATHEXT ?? '.EXE;.CMD;.BAT').split(';') : ['']
  for (const dir of (process.env.PATH ?? '').split(delimiter).filter(Boolean)) {
    for (const extension of extensions) {
      if (await access(join(dir, `${name}${extension}`), constants.X_OK).then(() => true, () => false)) return true
    }
  }
  return false
}

let cached: string | null = null

/** The Python interpreter to run: `python` on Windows, `python3` elsewhere, falling back to `python` when `python3` is not installed. */
export async function resolvePython(options: PythonOptions = {}): Promise<string> {
  const platform = options.platform ?? process.platform
  if (platform === 'win32') return 'python'
  if (!options.lookup && cached) return cached
  const found = (await (options.lookup ?? onPath)('python3')) ? 'python3' : 'python'
  if (!options.lookup) cached = found
  return found
}

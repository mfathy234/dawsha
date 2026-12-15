import { mkdir, readFile, realpath, rename, writeFile } from 'node:fs/promises'
import { dirname } from 'node:path'
import { DEFAULT_EXCEPTION_FILTERS, type SavedBreakpoints, type SourceBreakpoint } from '../../shared/debug'

export const BREAKPOINT_DEBOUNCE_MS = 2000
const MAX_PROJECTS = 200
const MAX_BREAKPOINTS = 2000

interface ProjectEntry { files: Record<string, SourceBreakpoint[]>; exceptions?: string[] }

const clean = (value: unknown): SourceBreakpoint[] => {
  if (!Array.isArray(value)) return []
  return value.flatMap((entry: Partial<SourceBreakpoint>) => {
    if (!entry || !Number.isInteger(entry.line) || (entry.line as number) < 1) return []
    return [{ line: entry.line as number, enabled: entry.enabled !== false, ...(typeof entry.condition === 'string' && entry.condition ? { condition: entry.condition.slice(0, 2000) } : {}), ...(typeof entry.hitCondition === 'string' && entry.hitCondition ? { hitCondition: entry.hitCondition.slice(0, 200) } : {}), ...(typeof entry.logMessage === 'string' && entry.logMessage ? { logMessage: entry.logMessage.slice(0, 2000) } : {}) }]
  })
}

/** Breakpoints per project in their own file. Writes are async, atomic and debounced; `flush` runs on quit. */
export class BreakpointStore {
  private projects: Record<string, ProjectEntry> | undefined
  private timer: ReturnType<typeof setTimeout> | undefined
  private writing: Promise<void> = Promise.resolve()
  private dirty = false
  constructor(private readonly file: string, private readonly delayMs = BREAKPOINT_DEBOUNCE_MS) {}

  private async load(): Promise<Record<string, ProjectEntry>> {
    if (this.projects) return this.projects
    const loaded: Record<string, ProjectEntry> = {}
    try {
      const parsed = JSON.parse(await readFile(this.file, 'utf8')) as { projects?: Record<string, ProjectEntry> }
      for (const [key, entry] of Object.entries(parsed.projects ?? {}).slice(0, MAX_PROJECTS)) {
        const files: Record<string, SourceBreakpoint[]> = {}
        for (const [path, items] of Object.entries(entry?.files ?? {})) if (clean(items).length) files[path] = clean(items)
        loaded[key] = { files, ...(Array.isArray(entry?.exceptions) ? { exceptions: entry.exceptions.filter((id) => typeof id === 'string') } : {}) }
      }
    } catch { /* first run or unreadable: start empty */ }
    this.projects = this.projects ?? loaded
    return this.projects
  }

  private async key(folder: string): Promise<string> {
    const real = await realpath(folder).catch(() => folder)
    return process.platform === 'win32' ? real.toLowerCase() : real
  }

  async get(folder: string): Promise<SavedBreakpoints> {
    const entry = (await this.load())[await this.key(folder)]
    const enabled = entry?.exceptions
    return {
      files: Object.fromEntries(Object.entries(entry?.files ?? {}).map(([path, items]) => [path, items.map((item) => ({ ...item }))])),
      exceptions: DEFAULT_EXCEPTION_FILTERS.map((filter) => ({ ...filter, enabled: enabled ? enabled.includes(filter.id) : filter.enabled }))
    }
  }

  async setFile(folder: string, file: string, items: SourceBreakpoint[]): Promise<void> {
    const projects = await this.load()
    const key = await this.key(folder)
    const entry = projects[key] ?? { files: {} }
    const next = clean(items)
    const files = { ...entry.files }
    if (next.length) files[file] = next
    else delete files[file]
    if (Object.values(files).reduce((sum, list) => sum + list.length, 0) > MAX_BREAKPOINTS) throw new Error('Too many breakpoints in this project.')
    projects[key] = { ...entry, files }
    this.schedule()
  }

  async setExceptions(folder: string, enabledIds: string[]): Promise<void> {
    const projects = await this.load()
    const key = await this.key(folder)
    projects[key] = { ...(projects[key] ?? { files: {} }), exceptions: enabledIds.filter((id) => DEFAULT_EXCEPTION_FILTERS.some((filter) => filter.id === id)) }
    this.schedule()
  }

  private schedule(): void {
    this.dirty = true
    clearTimeout(this.timer)
    this.timer = setTimeout(() => void this.flush(), this.delayMs)
    this.timer.unref?.()
  }

  flush(): Promise<void> {
    clearTimeout(this.timer)
    this.timer = undefined
    const projects = this.projects
    if (!projects || !this.dirty) return this.writing
    this.dirty = false
    const text = JSON.stringify({ projects })
    this.writing = this.writing.then(async () => {
      try {
        await mkdir(dirname(this.file), { recursive: true })
        const temp = `${this.file}.tmp`
        await writeFile(temp, text, 'utf8')
        await rename(temp, this.file)
      } catch { /* the next change writes again */ }
    })
    return this.writing
  }
}

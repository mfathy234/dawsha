import { isAbsolute, relative, resolve } from 'node:path'
import type { BuildProblem, HotReloadEvent, RunConfig } from '../../shared/debug'

const ANSI = /\u001b\[[0-9;]*[A-Za-z]/g
export const stripAnsi = (value: string): string => value.replace(ANSI, '')

const MSBUILD = /^\s*(?:\d+>)?(.+?)\((\d+)(?:,(\d+))?(?:,\d+,\d+)?\):\s+(error|warning)\s+([A-Za-z]+\d+)\s*:\s*(.*?)(?:\s+\[[^\]]+\])?\s*$/

/** MSBuild and compiler lines (`path(12,5): error CS1002: message [project]`) as problems with repo-relative paths. Repeats collapse. */
export function parseBuildProblems(output: string, root: string): BuildProblem[] {
  const seen = new Set<string>()
  const problems: BuildProblem[] = []
  for (const raw of stripAnsi(output).split(/\r?\n/)) {
    const match = MSBUILD.exec(raw)
    if (!match) continue
    const abs = isAbsolute(match[1]) ? match[1] : resolve(root, match[1])
    const rel = relative(root, abs).replace(/\\/g, '/')
    const file = rel.startsWith('..') || isAbsolute(rel) ? abs.replace(/\\/g, '/') : rel
    const problem: BuildProblem = { file, line: Number(match[2]), column: Number(match[3] ?? 1), severity: match[4] as 'error' | 'warning', code: match[5], message: match[6].trim() }
    const key = `${problem.file}:${problem.line}:${problem.column}:${problem.code}`
    if (seen.has(key)) continue
    seen.add(key)
    problems.push(problem)
    if (problems.length >= 200) break
  }
  return problems
}

export type WatchSignal =
  | { kind: 'changed'; file?: string }
  | { kind: 'building' }
  | { kind: 'applied'; ms?: number }
  | { kind: 'cannot-apply'; message: string }
  | { kind: 'ready' }

/** What one line of `dotnet watch` output says about Hot Reload, or null. */
export function parseWatchLine(line: string): WatchSignal | null {
  const text = stripAnsi(line).replace(/[^\x20-\x7e]/g, ' ').replace(/\s+/g, ' ').trim()
  if (!/dotnet watch|Now listening|Application started/i.test(text)) return null
  if (/hot reload (?:of changes )?succeeded|changes applied|\bapplied\b.*hot reload/i.test(text)) {
    const took = /\bapplied in (\d+) ?ms/i.exec(text)
    return took ? { kind: 'applied', ms: Number(took[1]) } : { kind: 'applied' }
  }
  if (/rude edit|unable to apply|cannot be applied|can't be applied|compilation errors|restart(?:ing)? (?:is )?(?:required|needed)/i.test(text)) return { kind: 'cannot-apply', message: text.replace(/^dotnet watch\s*/i, '') }
  const changed = /file (?:changed|updated|added|modified)\s*:?\s*(.+)$/i.exec(text)
  if (changed) return { kind: 'changed', file: changed[1].trim() }
  if (/building\.\.\.|\bbuild started\b/i.test(text)) return { kind: 'building' }
  if (/\bstarted\b|now listening|application started/i.test(text)) return { kind: 'ready' }
  return null
}

/** Turns watch signals into events with the time from the file change to the applied edit. */
export function createWatchTracker(appId: string, now: () => number = Date.now) {
  let changedAt = 0
  let file: string | undefined
  return (line: string): HotReloadEvent | null => {
    const signal = parseWatchLine(line)
    if (!signal) return null
    switch (signal.kind) {
      case 'changed': changedAt = now(); file = signal.file; return null
      case 'building': return { appId, outcome: 'building', message: 'Building your changes', ...(file ? { file } : {}) }
      case 'applied': {
        const ms = signal.ms ?? (changedAt ? now() - changedAt : undefined)
        const event: HotReloadEvent = { appId, outcome: 'applied', message: 'Changes applied to the running app', ...(file ? { file } : {}), ...(ms !== undefined ? { ms } : {}) }
        changedAt = 0
        return event
      }
      case 'cannot-apply': return { appId, outcome: 'cannot-apply', message: signal.message, ...(file ? { file } : {}) }
      default: return null
    }
  }
}

const URL_IN_OUTPUT = /https?:\/\/(?:localhost|127\.0\.0\.1|\[::1\]|0\.0\.0\.0)(?::\d{2,5})?[^\s"'<>)\]]*/i
/** The first local address a program printed ("Now listening on: http://localhost:5000", "Local: http://localhost:5173/"). */
export function urlFromOutput(output: string): string | undefined {
  const found = URL_IN_OUTPUT.exec(stripAnsi(output))?.[0]
  return found?.replace(/[.,;]+$/, '').replace('0.0.0.0', 'localhost')
}

export const portOf = (url: string | undefined): number | null => {
  if (!url) return null
  try {
    const parsed = new URL(url)
    return parsed.port ? Number(parsed.port) : parsed.protocol === 'https:' ? 443 : 80
  } catch { return null }
}

export interface PortRewrite { env: Record<string, string>; args: string; url: string | undefined }

/** Moves a configuration to another port: the address, ASPNETCORE_URLS or PORT, and `--port` for scripts. */
export function rewritePort(config: Pick<RunConfig, 'kind' | 'url' | 'args' | 'command'>, port: number): PortRewrite {
  const url = config.url ? config.url.replace(/:(\d+)(?=\/|$)/, `:${port}`) : `http://localhost:${port}`
  if (config.kind === 'net') return { env: { ASPNETCORE_URLS: url, DOTNET_URLS: url }, args: config.args, url }
  if (config.kind === 'node') {
    const hasFlag = /--port[ =]\d+/.test(config.args)
    const args = hasFlag ? config.args.replace(/--port[ =]\d+/, `--port ${port}`) : /^run\b/.test(config.args) ? `${config.args} -- --port ${port}` : config.args
    return { env: { PORT: String(port) }, args, url }
  }
  return { env: { PORT: String(port) }, args: config.args, url }
}

/** Runs async jobs one after another per key: the build lane of a checkout. */
export function createBuildLane() {
  const tails = new Map<string, Promise<void>>()
  return {
    async acquire(key: string): Promise<() => void> {
      const previous = tails.get(key) ?? Promise.resolve()
      let release!: () => void
      const mine = new Promise<void>((resolve) => { release = resolve })
      const tail = previous.then(() => mine)
      tails.set(key, tail)
      void tail.then(() => { if (tails.get(key) === tail) tails.delete(key) })
      await previous
      let done = false
      return () => { if (!done) { done = true; release() } }
    },
    async run<T>(key: string, job: () => Promise<T>): Promise<T> {
      const release = await this.acquire(key)
      try { return await job() } finally { release() }
    },
    busy: (key: string): boolean => tails.has(key)
  }
}
export type BuildLane = ReturnType<typeof createBuildLane>

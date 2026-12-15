import { randomUUID } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { DepsCheck, DepsOutput, DepsUpdateStart } from '../shared/depsApi'
import { checkCommand, displayCommand, npmOutdatedError, parseOutdated, requirementNames, updateCommands, type DepsProject, type UpdateTarget } from '../shared/depsOutdated'
import { detectProjectsIn, type DepsRunner } from './depsRunner'

const MAX_CONCURRENT = 2
const MAX_STREAMED = 400_000

const lastLine = (text: string): string => text.split(/\r?\n/).map((line) => line.trim()).filter(Boolean).pop() ?? ''

/** Runs package-manager commands one per project and two at a time, and keeps the last check of each project in memory. */
export class DepsService {
  private readonly active = new Map<string, AbortController>()
  private readonly cache = new Map<string, Extract<DepsCheck, { ok: true }>>()
  private readonly waiting: Array<() => void> = []
  private running = 0

  constructor(private readonly runner: DepsRunner, private readonly emit: (event: DepsOutput) => void) {}

  scan(root: string): Promise<DepsProject[]> {
    return detectProjectsIn(root)
  }

  cached(root: string, projectId: string): DepsCheck | null {
    return this.cache.get(`${root}\0${projectId}`) ?? null
  }

  cancel(root: string, projectId: string): void {
    this.active.get(`${root}\0${projectId}`)?.abort()
  }

  closeAll(): void {
    for (const controller of this.active.values()) controller.abort()
  }

  private async slot(signal: AbortSignal): Promise<boolean> {
    if (this.running >= MAX_CONCURRENT) await new Promise<void>((resolve) => this.waiting.push(resolve))
    if (signal.aborted) {
      this.release(false)
      return false
    }
    this.running++
    return true
  }

  private release(held = true): void {
    if (held) this.running--
    this.waiting.shift()?.()
  }

  private async project(root: string, projectId: string): Promise<DepsProject | null> {
    return (await this.scan(root)).find((entry) => entry.id === projectId) ?? null
  }

  async check(root: string, projectId: string): Promise<DepsCheck> {
    const key = `${root}\0${projectId}`
    if (this.active.has(key)) return { ok: false, error: 'This project is already being checked or updated.' }
    const project = await this.project(root, projectId)
    if (!project) return { ok: false, error: 'That project is no longer in this folder. Scan again.' }
    const controller = new AbortController()
    this.active.set(key, controller)
    try {
      if (!(await this.slot(controller.signal))) return { ok: false, error: 'Stopped.', cancelled: true }
      try {
        const cwd = project.manager === 'dotnet' ? root : join(root, project.dir)
        const run = await this.runner(checkCommand(project.manager, project.file), cwd, () => undefined, controller.signal)
        if (controller.signal.aborted) return { ok: false, error: 'Stopped.', cancelled: true }
        if (run.error) return { ok: false, error: run.error }
        const json = project.manager === 'npm' || project.manager === 'pnpm' || project.manager === 'yarn'
        const problem = json && project.manager !== 'yarn' ? npmOutdatedError(run.stdout) : null
        if (problem) return { ok: false, error: problem }
        if (run.code !== 0 && !(json && run.code === 1)) return { ok: false, error: lastLine(run.stderr) || lastLine(run.stdout) || `${project.manager} exited with code ${run.code}.` }
        const requirements = project.manager === 'pip' && project.file.endsWith('requirements.txt') ? requirementNames(await readFile(join(root, project.file), 'utf8').catch(() => '')) : undefined
        const packages = parseOutdated(project.manager, run.stdout, requirements)
        const warning = project.manager === 'dotnet' && packages.length === 0 ? run.stdout.split('\n').find((line) => /\berror\b/i.test(line))?.trim() : undefined
        if (warning) return { ok: false, error: warning }
        const result = { ok: true as const, packages, checkedAt: Date.now() }
        this.cache.set(key, result)
        return result
      } finally {
        this.release()
      }
    } finally {
      this.active.delete(key)
    }
  }

  async update(root: string, projectId: string, targets: UpdateTarget[]): Promise<DepsUpdateStart> {
    const key = `${root}\0${projectId}`
    if (this.active.has(key)) return { ok: false, error: 'This project is already being checked or updated.' }
    const project = await this.project(root, projectId)
    if (!project) return { ok: false, error: 'That project is no longer in this folder. Scan again.' }
    let commands
    try {
      commands = updateCommands(project.manager, project.file, targets)
    } catch (error) {
      return { ok: false, error: error instanceof Error ? error.message : 'These packages cannot be updated.' }
    }
    if (commands.length === 0) return { ok: false, error: 'Choose at least one package.' }
    const updateId = randomUUID()
    const controller = new AbortController()
    this.active.set(key, controller)
    void (async () => {
      let streamed = 0
      const send = (text: string): void => {
        if (streamed >= MAX_STREAMED) return
        const part = text.slice(0, MAX_STREAMED - streamed)
        streamed += part.length
        this.emit({ updateId, text: part + (streamed >= MAX_STREAMED ? '\n[output cut]\n' : '') })
      }
      try {
        if (!(await this.slot(controller.signal))) {
          this.emit({ updateId, done: { ok: false, code: null, error: 'Stopped.' } })
          return
        }
        try {
          const cwd = project.manager === 'dotnet' ? root : join(root, project.dir)
          for (const command of commands) {
            send(`$ ${displayCommand(command)}\n`)
            const run = await this.runner(command, cwd, send, controller.signal)
            if (run.error || run.code !== 0) {
              this.emit({ updateId, done: { ok: false, code: run.code, error: run.error ?? `Exited with code ${run.code}.` } })
              return
            }
          }
          this.cache.delete(key)
          this.emit({ updateId, done: { ok: true, code: 0 } })
        } finally {
          this.release()
        }
      } finally {
        this.active.delete(key)
      }
    })()
    return { ok: true, updateId, commands: commands.map(displayCommand) }
  }
}

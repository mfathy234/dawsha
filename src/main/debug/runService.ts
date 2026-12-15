import { spawn as nodeSpawn, type SpawnOptions } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { realpath } from 'node:fs/promises'
import { StringDecoder } from 'node:string_decoder'
import { extname } from 'node:path'
import { testDebugConfig } from './testConfig'
import { DEBUG_LIMITS, DEFAULT_EXCEPTION_FILTERS, type BuildProblem, type DebugEvent, type OutputCategory, type PortOwner, type RunApp, type RunMode, type RunOptions, type RunOutcome, type SavedBreakpoints, type ToolchainId } from '../../shared/debug'
import { portInUse } from '../../shared/devPorts'
import type { RunCommand } from '../../shared/runCommands'
import { killRunTree, prepareRunCommand } from '../runCommands/processes'
import { runPath } from '../runCommands/paths'
import type { Toolchain } from '../toolchain'
import { listConfigs, splitCommandLine, type ResolvedConfig } from './configs'
import { buildLaunchRequest, type LaunchResult } from './launchRequests'
import { buildLane, type BuildLane } from '../buildLane'
import { createWatchTracker, parseBuildProblems, portOf, rewritePort, stripAnsi, urlFromOutput } from './runParsers'
import { explainDebugError } from './permissionErrors'
import { configHash } from './trustStore'
import type { DebugSessions } from './types'

interface Child {
  pid?: number
  stdout: { on(event: 'data', listener: (chunk: Buffer) => void): unknown } | null
  stderr: { on(event: 'data', listener: (chunk: Buffer) => void): unknown } | null
  on(event: 'error', listener: (error: Error) => void): unknown
  on(event: 'close', listener: (code: number | null) => void): unknown
}

export interface PortsPort {
  owner(port: number): Promise<PortOwner | null>
  stop(pid: number, port: number): Promise<boolean>
}

export interface RunServiceDeps {
  emit(event: DebugEvent): void
  toolchain: Toolchain
  sessions(): Promise<DebugSessions>
  breakpoints(folder: string): Promise<SavedBreakpoints>
  ports: PortsPort
  /** Approved hashes of committed configurations; without it every configuration runs. */
  trust?: { get(folder: string, id: string): Promise<string | undefined>; set(folder: string, id: string, hash: string): Promise<void> }
  spawn?: (file: string, args: string[], options: SpawnOptions) => Child
  kill?: (pid: number) => Promise<void>
  lane?: BuildLane
  now?: () => number
  /** The fake DAP adapter file when DAWSHA_FAKE_DAP is on. */
  fakeAdapter?: string | null
  earlyExitMs?: number
}

interface Rec {
  app: RunApp
  config: ResolvedConfig
  options: RunOptions
  ring: string
  seq: number
  pending: Map<OutputCategory, string>
  flush?: ReturnType<typeof setTimeout>
  child?: Child
  releaseLane?: () => void
  exited: Promise<void>
  markExited(): void
  sawExit: boolean
  stopping?: Promise<void>
  /** Stop was pressed: a start still waiting on the build lane, a build or the debugger must not go on to spawn the app. */
  cancelled?: boolean
}

const SOURCE_EXT = new Set(['.cs', '.csproj', '.razor', '.cshtml', '.ts', '.tsx', '.js', '.mjs', '.cjs', '.jsx', '.py', '.json', '.props', '.targets'])
const ACTIVE = new Set(['building', 'starting', 'running', 'stopping'])
const HOT_READY_MS = 120_000

const fail = (message: string): RunOutcome => ({ ok: false, kind: 'error', message })
const basicProject = (config: ResolvedConfig): string | undefined => config.project

export function createRunService(deps: RunServiceDeps) {
  const apps = new Map<string, Rec>()
  const lane = deps.lane ?? buildLane
  const now = deps.now ?? Date.now
  const spawn = deps.spawn ?? ((file, args, options) => nodeSpawn(file, args, options) as unknown as Child)
  const kill = deps.kill ?? killRunTree
  let appsTimer: ReturnType<typeof setTimeout> | undefined
  let closed = false
  let sessionListener: (() => void) | undefined

  const list = (): RunApp[] => [...apps.values()].map((rec) => ({ ...rec.app }))
  function publish(immediate = false): void {
    if (closed) return
    if (immediate) { clearTimeout(appsTimer); appsTimer = undefined; deps.emit({ type: 'apps', apps: list() }); return }
    appsTimer ??= setTimeout(() => { appsTimer = undefined; if (!closed) deps.emit({ type: 'apps', apps: list() }) }, 60)
  }

  function flushOutput(rec: Rec): void {
    clearTimeout(rec.flush)
    rec.flush = undefined
    for (const [category, text] of rec.pending) deps.emit({ type: 'output', appId: rec.app.id, text, category, seq: rec.seq })
    rec.pending.clear()
  }

  function append(rec: Rec, text: string, category: OutputCategory = 'stdout'): void {
    if (!text) return
    rec.ring = (rec.ring + text).slice(-DEBUG_LIMITS.outputKeepBytes)
    rec.seq += text.length
    rec.pending.set(category, (rec.pending.get(category) ?? '') + text)
    rec.flush ??= setTimeout(() => flushOutput(rec), DEBUG_LIMITS.outputBatchMs)
    if (!rec.app.url) {
      const url = urlFromOutput(text)
      if (url) { rec.app.url = url; publish() }
    }
  }

  function pruneFinished(): void {
    for (const [id, rec] of apps) {
      if (apps.size <= 24) break
      if (!ACTIVE.has(rec.app.status)) apps.delete(id)
    }
  }

  function setStatus(rec: Rec, status: RunApp['status'], exitCode?: number | null): void {
    rec.app.status = status
    if (exitCode !== undefined) rec.app.exitCode = exitCode
    publish(!ACTIVE.has(status))
  }

  function finish(rec: Rec, status: RunApp['status'], exitCode: number | null): void {
    if (rec.sawExit) return
    rec.sawExit = true
    flushOutput(rec)
    rec.releaseLane?.()
    rec.releaseLane = undefined
    setStatus(rec, rec.app.status === 'stopping' ? 'exited' : status, exitCode)
    rec.markExited()
  }

  async function ownerOf(port: number): Promise<PortOwner | null> {
    try { return await deps.ports.owner(port) } catch { return null }
  }

  function commandOf(config: ResolvedConfig, args: string): RunCommand {
    const base = { id: config.id, name: config.name, cwd: config.cwd, source: config.source, display: `${config.command} ${args}`.trim() }
    if (config.kind === 'custom') return { ...base, shellCommand: `${config.command} ${args}`.trim() }
    return { ...base, executable: config.command as RunCommand['executable'], args: splitCommandLine(args) }
  }

  function attach(rec: Rec, child: Child, watch: boolean): void {
    rec.child = child
    rec.app.pid = child.pid
    const tracker = watch ? createWatchTracker(rec.app.id, now) : null
    let lineBuffer = ''
    const onText = (text: string, category: OutputCategory): void => {
      append(rec, text, category)
      if (!tracker) return
      lineBuffer += text
      const lines = lineBuffer.split(/\r?\n/)
      lineBuffer = lines.pop() ?? ''
      for (const line of lines) {
        const event = tracker(line)
        if (event) deps.emit({ type: 'hot', hot: event })
        if (rec.releaseLane && /\bstarted\b|now listening|hot reload|applied/i.test(stripAnsi(line))) { rec.releaseLane(); rec.releaseLane = undefined; if (rec.app.status === 'building') setStatus(rec, 'running') }
      }
    }
    const out = new StringDecoder('utf8')
    const err = new StringDecoder('utf8')
    child.stdout?.on('data', (chunk) => onText(out.write(chunk), 'stdout'))
    child.stderr?.on('data', (chunk) => onText(err.write(chunk), 'stderr'))
    child.on('error', (error) => { append(rec, `\nRun failed: ${error.message}\n`, 'stderr'); finish(rec, 'failed', null) })
    child.on('close', (code) => {
      append(rec, out.end() + err.end())
      finish(rec, rec.app.status === 'stopping' || code === 0 ? 'exited' : 'failed', code)
    })
  }

  async function runBuild(rec: Rec, project: string, root: string): Promise<BuildProblem[] | null> {
    const launch = prepareRunCommand({ id: 'build', name: 'build', cwd: '.', source: project, display: 'dotnet build', executable: 'dotnet', args: ['build', project, '--nologo', '-v:minimal', '-consoleLoggerParameters:NoSummary'] })
    return await new Promise<BuildProblem[] | null>((resolve) => {
      let output = ''
      let child: Child
      try { child = spawn(launch.file, launch.args, { cwd: root, env: launch.env ?? process.env, windowsHide: true, detached: process.platform !== 'win32', stdio: ['ignore', 'pipe', 'pipe'] }) } catch (error) {
        append(rec, `${(error as Error).message}\n`, 'stderr')
        return resolve([{ file: project, line: 1, column: 1, severity: 'error', code: 'DAWSHA', message: (error as Error).message }])
      }
      rec.child = child
      const decoder = new StringDecoder('utf8')
      const take = (chunk: Buffer): void => { const text = decoder.write(chunk); output += text; append(rec, text) }
      child.stdout?.on('data', take)
      child.stderr?.on('data', take)
      child.on('error', (error) => resolve([{ file: project, line: 1, column: 1, severity: 'error', code: 'DAWSHA', message: error.message }]))
      child.on('close', (code) => {
        rec.child = undefined
        const problems = parseBuildProblems(output, root)
        deps.emit({ type: 'build', appId: rec.app.id, problems })
        if (code === 0) return resolve(problems.some((problem) => problem.severity === 'error') ? problems : [])
        const failed: BuildProblem = { file: project, line: 1, column: 1, severity: 'error', code: 'BUILD', message: rec.cancelled ? 'The build was stopped.' : `The build failed (exit code ${code ?? 'none'}).` }
        resolve(problems.some((problem) => problem.severity === 'error') ? problems : [...problems, failed])
      })
    })
  }

  async function targetPath(rec: Rec, project: string, root: string): Promise<string | null> {
    const launch = prepareRunCommand({ id: 'tp', name: 'tp', cwd: '.', source: project, display: 'dotnet msbuild', executable: 'dotnet', args: ['msbuild', project, '-getProperty:TargetPath', '-nologo'] })
    return await new Promise((resolve) => {
      let output = ''
      const child = spawn(launch.file, launch.args, { cwd: root, env: launch.env ?? process.env, windowsHide: true, detached: process.platform !== 'win32', stdio: ['ignore', 'pipe', 'pipe'] })
      if (!rec.child) rec.child = child
      child.stdout?.on('data', (chunk) => { output += chunk.toString('utf8') })
      child.on('error', () => resolve(null))
      child.on('close', (code) => {
        if (rec.child === child) rec.child = undefined
        if (code !== 0) return resolve(null)
        const text = output.trim()
        try { resolve(text.startsWith('{') ? (JSON.parse(text).Properties?.TargetPath ?? null) : text.split(/\r?\n/).pop() || null) } catch { resolve(null) }
      })
    })
  }

  async function newRec(root: string, config: ResolvedConfig, mode: RunMode, options: RunOptions, url: string | undefined): Promise<Rec> {
    let markExited!: () => void
    const exited = new Promise<void>((resolve) => { markExited = resolve })
    const app: RunApp = { id: randomUUID(), configId: config.id, folder: root, name: config.app, kind: config.kind, mode, status: 'starting', startedAt: now(), ...(url ? { url } : {}) }
    const rec: Rec = { app, config, options, ring: '', seq: 0, pending: new Map(), exited, markExited, sawExit: false }
    apps.set(app.id, rec)
    pruneFinished()
    return rec
  }

  async function run(folder: string, configId: string, mode: RunMode, options: RunOptions = {}): Promise<RunOutcome> {
    if (closed) return fail('Dawsha is closing.')
    const root = await realpath(folder)
    let config: ResolvedConfig | undefined
    if (options.test && mode !== 'debug') return fail('A single test can only be debugged.')
    if (options.test) {
      const made = await testDebugConfig(root, options.test)
      if (typeof made === 'string') return fail(made)
      config = made
    } else config = (await listConfigs(root)).configs.find((item) => item.id === configId)
    if (!config) return fail('That configuration is no longer there. Pick another one.')
    if (config.custom && deps.trust) {
      const hash = configHash(config)
      const known = await deps.trust.get(root, config.id)
      if (known !== hash) return { ok: false, kind: 'needs-trust', configId: config.id, name: config.name, command: config.command, args: config.args, cwd: config.cwd, env: { ...config.env }, reason: known ? 'changed' : 'new', hash }
    }
    if (mode === 'debug' && !config.canDebug) return fail(`${config.name} cannot be debugged.`)
    if (mode === 'hot' && !config.canHot) return fail(`${config.name} does not support Hot Reload.`)
    const active = [...apps.values()].filter((rec) => ACTIVE.has(rec.app.status))
    if (active.length >= DEBUG_LIMITS.maxRunning) return fail('Eight apps are already running. Stop one first.')
    const project = basicProject(config)
    const sameProject = (rec: Rec): boolean => rec.app.folder === root && !!project && rec.config.project === project
    if (active.some((rec) => sameProject(rec) && rec.app.mode !== mode && (rec.app.mode === 'hot' || mode === 'hot'))) {
      return fail('Hot Reload and Run or Debug cannot use the same project at once. Stop the other run first.')
    }
    if (active.some((rec) => rec.app.folder === root && rec.app.configId === config.id)) return fail(`${config.app} is already running. Stop it before starting it again.`)
    if (active.some((rec) => sameProject(rec) && (rec.app.mode === 'hot' || mode === 'hot'))) {
      return fail('Hot Reload cannot share a project with another run. Stop the other run first.')
    }

    const rewrite = options.port ? rewritePort(config, options.port) : null
    const args = rewrite ? rewrite.args : config.args
    const url = rewrite?.url ?? config.url
    const env: Record<string, string> = { ...config.env, ...(rewrite?.env ?? {}) }
    if (!rewrite && config.kind === 'net' && config.url && !env.ASPNETCORE_URLS && !config.custom) env.ASPNETCORE_URLS = config.url
    const port = options.port ?? portOf(config.url)
    if (port && config.kind !== 'docker' && (config.kind === 'net' || config.url)) {
      const owner = await ownerOf(port)
      if (owner) return { ok: false, kind: 'port-in-use', configId: config.id, port, owner }
    }

    let launchIt: LaunchResult | null = null
    if (mode === 'debug') {
      const prefer: ToolchainId | null = config.kind === 'net' ? await deps.toolchain.dotnetDebugger() : config.kind === 'node' ? 'js-debug' : config.kind === 'python' ? 'debugpy' : null
      if (prefer) {
        const first = await deps.toolchain.status(prefer)
        const fallback = prefer === 'sharpdbg' ? await deps.toolchain.status('netcoredbg') : null
        if (!first.installed && !(fallback?.installed)) return { ok: false, kind: 'debugger-missing', toolchain: first }
      }
    }

    const rec = await newRec(root, config, mode, options, url)
    const cwd = await runPath(root, config.cwd, true).catch(() => root)
    const spawnEnv = { ...process.env, ...env }
    setStatus(rec, config.kind === 'net' && project ? 'building' : 'starting', undefined)
    publish(true)

    const failBuild = (problems: BuildProblem[]): RunOutcome => {
      setStatus(rec, 'failed', 1)
      rec.markExited()
      rec.sawExit = true
      return { ok: false, kind: 'build-failed', appId: rec.app.id, problems }
    }
    const stoppedEarly = (): RunOutcome => {
      rec.releaseLane?.()
      rec.releaseLane = undefined
      finish(rec, 'exited', null)
      return fail('Stopped before it started.')
    }
    try {
      if (mode === 'debug') {
        let dll: string | undefined
        if (config.kind === 'net' && project) {
          const problems = await lane.run(root, async () => (rec.cancelled ? null : await runBuild(rec, project, root)))
          if (rec.cancelled) return stoppedEarly()
          if (problems && problems.some((problem) => problem.severity === 'error')) return failBuild(problems)
          dll = (await targetPath(rec, project, root)) ?? undefined
          if (rec.cancelled) return stoppedEarly()
          if (!dll) { setStatus(rec, 'failed', 1); rec.markExited(); return fail('Could not find the built program of this project.') }
        }
        const breakpoints = await deps.breakpoints(root)
        if (rec.cancelled) return stoppedEarly()
        const exceptions = breakpoints.exceptions.length ? breakpoints.exceptions : DEFAULT_EXCEPTION_FILTERS
        launchIt = await buildLaunchRequest({ config, root, cwd, appId: rec.app.id, env: { ...(Object.fromEntries(Object.entries(spawnEnv).filter(([, value]) => typeof value === 'string')) as Record<string, string>) }, dll, extraArgs: args, breakpoints: breakpoints.files, exceptions, toolchain: deps.toolchain, fakeAdapter: deps.fakeAdapter ?? null })
        if (!launchIt.ok) {
          apps.delete(rec.app.id)
          publish(true)
          if ('missing' in launchIt) return { ok: false, kind: 'debugger-missing', toolchain: await deps.toolchain.status(launchIt.missing) }
          return fail(explainDebugError(launchIt.error))
        }
        setStatus(rec, 'starting')
        const sessions = await deps.sessions()
        if (rec.cancelled) return stoppedEarly()
        const session = await sessions.start(launchIt.request)
        rec.app.sessionId = session.id
        if (rec.cancelled) {
          await sessions.control(session.id, 'stop').catch(() => undefined)
          return stoppedEarly()
        }
        if (rec.app.status === 'starting') setStatus(rec, 'running')
        return { ok: true, app: { ...rec.app } }
      }

      if (mode === 'hot' && project) {
        rec.releaseLane = await lane.acquire(root)
        if (rec.cancelled) return stoppedEarly()
        const profileTail = config.profile ? ['--launch-profile', config.profile] : ['--no-launch-profile']
        const hotArgs = ['watch', '--non-interactive', '--project', project, 'run', '--', ...profileTail, ...(config.appArgs.length ? ['--', ...config.appArgs] : [])]
        const launch = prepareRunCommand({ id: config.id, name: config.name, cwd: config.cwd, source: config.source, display: 'dotnet watch', executable: 'dotnet', args: hotArgs })
        setStatus(rec, 'building')
        attach(rec, spawn(launch.file, launch.args, { cwd, env: { ...spawnEnv, ...(launch.env ?? {}) }, windowsHide: true, detached: process.platform !== 'win32', stdio: ['ignore', 'pipe', 'pipe'] }), true)
        const timer = setTimeout(() => { rec.releaseLane?.(); rec.releaseLane = undefined; if (rec.app.status === 'building') setStatus(rec, 'running') }, HOT_READY_MS)
        void rec.exited.then(() => clearTimeout(timer))
      } else {
        let runArgs = args
        if (config.kind === 'net' && project && /^run\b/.test(runArgs) && !runArgs.includes('--no-build')) {
          const problems = await lane.run(root, async () => (rec.cancelled ? null : await runBuild(rec, project, root)))
          if (rec.cancelled) return stoppedEarly()
          if (problems && problems.some((problem) => problem.severity === 'error')) return failBuild(problems)
          runArgs = runArgs.replace(/^run\b/, 'run --no-build')
        }
        const launch = prepareRunCommand(commandOf(config, runArgs))
        attach(rec, spawn(launch.file, launch.args, { cwd, env: { ...spawnEnv, ...(launch.env ?? {}) }, windowsHide: true, detached: process.platform !== 'win32', shell: launch.shell ?? false, stdio: ['ignore', 'pipe', 'pipe'] }), false)
        setStatus(rec, 'running')
      }
      return await earlyOutcome(rec, mode)
    } catch (error) {
      rec.releaseLane?.()
      rec.releaseLane = undefined
      if (!rec.sawExit) { rec.sawExit = true; setStatus(rec, 'failed', null); rec.markExited() }
      return fail(mode === 'debug' ? explainDebugError((error as Error).message) : (error as Error).message)
    }
  }

  async function trustConfig(folder: string, configId: string, hash: string): Promise<boolean> {
    if (!deps.trust) return false
    const root = await realpath(folder)
    const config = (await listConfigs(root)).configs.find((item) => item.id === configId)
    if (!config?.custom || configHash(config) !== hash) return false
    await deps.trust.set(root, config.id, hash)
    return true
  }

  async function earlyOutcome(rec: Rec, mode: RunMode): Promise<RunOutcome> {
    const wait = deps.earlyExitMs ?? 1200
    if (wait > 0 && mode !== 'debug') {
      const exitedEarly = await Promise.race([rec.exited.then(() => true), new Promise<boolean>((resolve) => setTimeout(() => resolve(false), wait))])
      if (exitedEarly && rec.app.status === 'failed') {
        const taken = portInUse(rec.ring)
        if (taken) return { ok: false, kind: 'port-in-use', configId: rec.config.id, port: taken, owner: await ownerOf(taken) }
        const last = stripAnsi(rec.ring).trim().split(/\r?\n/).slice(-3).join(' ').slice(0, 300)
        return fail(last ? `${rec.config.app} stopped right away: ${last}` : `${rec.config.app} stopped right away.`)
      }
    }
    return { ok: true, app: { ...rec.app } }
  }

  async function stop(appId: string): Promise<void> {
    const rec = apps.get(appId)
    if (!rec || !ACTIVE.has(rec.app.status)) return
    if (rec.stopping) return rec.stopping
    rec.cancelled = true
    rec.app.status = 'stopping'
    publish(true)
    rec.stopping = (async () => {
      try {
        if (rec.app.sessionId) {
          const sessions = await deps.sessions()
          await sessions.control(rec.app.sessionId, 'stop').catch(() => undefined)
        } else if (rec.child?.pid) await kill(rec.child.pid).catch((error: Error) => { if (!rec.sawExit) throw error })
        else if (!rec.child) finish(rec, 'exited', null)
        await Promise.race([rec.exited, new Promise<void>((resolve) => setTimeout(resolve, 6000))])
        if (!rec.sawExit) finish(rec, 'exited', null)
      } catch (error) {
        rec.stopping = undefined
        if (rec.app.status === 'stopping') setStatus(rec, 'running')
        append(rec, '\nCould not stop this app. Try Stop again.\n', 'stderr')
        throw error
      }
    })()
    return rec.stopping
  }

  return {
    run,
    stop,
    list,
    trustConfig,
    async stopAll(folder: string): Promise<void> {
      await Promise.allSettled([...apps.values()].filter((rec) => rec.app.folder === folder && ACTIVE.has(rec.app.status)).map((rec) => stop(rec.app.id)))
    },
    async restart(appId: string): Promise<RunOutcome> {
      const rec = apps.get(appId)
      if (!rec) return fail('That app is no longer there.')
      const { folder, mode } = rec.app
      const { id, options } = { id: rec.config.id, options: rec.options }
      await stop(appId)
      await rec.exited
      apps.delete(appId)
      return run(folder, id, mode, options)
    },
    output(appId: string): { text: string; seq: number } {
      const rec = apps.get(appId)
      return { text: rec?.ring ?? '', seq: rec?.seq ?? 0 }
    },
    async stopPortOwner(pid: number, port: number): Promise<boolean> {
      return deps.ports.stop(pid, port)
    },
    fileSaved(folder: string, path: string): void {
      if (!SOURCE_EXT.has(extname(path).toLowerCase())) return
      for (const rec of apps.values()) {
        if (rec.app.folder !== folder || rec.app.mode !== 'debug' || !ACTIVE.has(rec.app.status) || rec.app.restartNeeded) continue
        rec.app.restartNeeded = true
        publish()
      }
    },
    /** Session output and endings feed the app they belong to. */
    onSessionEvent(event: DebugEvent): void {
      if (event.type === 'output') {
        const rec = apps.get(event.appId)
        if (rec) append(rec, event.text, event.category)
      } else if (event.type === 'session') {
        const rec = apps.get(event.session.appId)
        if (!rec) return
        rec.app.sessionId = event.session.id
        if (event.session.state === 'ended') finish(rec, 'exited', rec.app.exitCode ?? 0)
        else if (rec.app.status === 'starting') setStatus(rec, 'running')
      }
    },
    async dispose(): Promise<void> {
      closed = true
      clearTimeout(appsTimer)
      sessionListener?.()
      await Promise.allSettled([...apps.values()].filter((rec) => ACTIVE.has(rec.app.status)).map((rec) => (rec.app.sessionId ? Promise.resolve() : rec.child?.pid ? kill(rec.child.pid) : Promise.resolve())))
    }
  }
}

export type RunService = ReturnType<typeof createRunService>

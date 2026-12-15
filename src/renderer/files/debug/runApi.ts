import type { DebugControl, RunApp, RunConfig, RunMode, RunOptions, RunOutcome } from '../../../shared/debug'
import { api } from '../../api'
import { confirmDialog } from '../../components/dialogs'
import { toast } from '../../components/toast'
import { nextPort } from './model'
import { reportBuildProblems } from './problemsBridge'
import { debugStore } from './store'
import { askTrust } from './trustPrompt'

const available = (): boolean => typeof api.debug?.run === 'function'

async function handle(outcome: RunOutcome, configId: string, mode: RunMode, options?: RunOptions): Promise<RunApp | null> {
  if (outcome.ok) {
    debugStore.fail(null)
    reportBuildProblems(configId, [])
    return outcome.app
  }
  if (outcome.kind === 'needs-trust') {
    const folder = debugStore.folder
    if (!folder) return null
    const answer = await askTrust(folder, outcome)
    if (answer === 'cancelled') return null
    return runConfiguration(configId, mode, options)
  }
  if (outcome.kind === 'port-in-use') debugStore.fail({ kind: 'port', configId, mode, port: outcome.port, owner: outcome.owner })
  else if (outcome.kind === 'build-failed') {
    debugStore.problems.set(outcome.appId, outcome.problems)
    reportBuildProblems(configId, outcome.problems)
    debugStore.fail({ kind: 'build', appId: outcome.appId, problems: outcome.problems })
  } else if (outcome.kind === 'debugger-missing') {
    debugStore.missing = outcome.toolchain
    debugStore.pending = { configId, mode }
    debugStore.fail(null)
    window.dispatchEvent(new CustomEvent('dawsha:debugger-missing'))
  } else {
    debugStore.fail({ kind: 'error', message: outcome.message })
    toast(outcome.message)
  }
  return null
}

/** Starts a configuration of the current checkout. Also what the Explorer's right-click Run / Debug entries call. */
export async function runConfiguration(configId: string, mode: RunMode, options?: RunOptions): Promise<RunApp | null> {
  const folder = debugStore.folder
  if (!folder || !available()) return null
  debugStore.fail(null)
  const outcome = await api.debug.run(folder, configId, mode, options).catch((error: Error): RunOutcome => ({ ok: false, kind: 'error', message: error.message }))
  return handle(outcome, configId, mode, options)
}

/** Configurations that start from a file of the checkout (a project, a package.json, a script), for the Explorer's right-click menu. */
export function configsForPath(path: string, prefix = ''): RunConfig[] {
  const rel = prefix && path.startsWith(prefix) ? path.slice(prefix.length) : path
  return debugStore.configs.filter((config) => config.source === rel || config.entry?.path === rel)
}

export async function runSelected(mode: RunMode): Promise<void> {
  const config = debugStore.config
  if (config) await runConfiguration(config.id, mode)
}

export async function stopApp(app: RunApp): Promise<void> {
  await api.debug.stop(app.id).catch((error: Error) => toast(error.message))
}

export async function stopLatest(): Promise<void> {
  const app = debugStore.live[debugStore.live.length - 1]
  if (app) await stopApp(app)
}

export async function stopAll(): Promise<void> {
  if (debugStore.folder) await api.debug.stopAll(debugStore.folder).catch((error: Error) => toast(error.message))
}

export async function restartApp(app: RunApp): Promise<void> {
  const outcome = await api.debug.restart(app.id).catch((error: Error): RunOutcome => ({ ok: false, kind: 'error', message: error.message }))
  await handle(outcome, app.configId, app.mode)
}

export async function restartLatest(): Promise<void> {
  const app = debugStore.live[debugStore.live.length - 1]
  if (app) await restartApp(app)
}

export async function useNextPort(): Promise<void> {
  const failure = debugStore.failure
  if (failure?.kind === 'port') await runConfiguration(failure.configId, failure.mode, { port: nextPort(failure.port) })
}

export async function stopPortOwner(): Promise<void> {
  const failure = debugStore.failure
  if (failure?.kind !== 'port' || !failure.owner) return
  const { owner, port } = failure
  const label = owner.name || `process ${owner.pid}`
  const sure = await confirmDialog({
    title: `Stop ${label}?`,
    body: `${label} (PID ${owner.pid}) is using port ${port}. Stopping it ends that program and everything it started.`,
    confirmLabel: `Stop ${label}`
  })
  if (!sure) return
  const stopped = await api.debug.stopPortOwner(owner.pid, port).catch(() => false)
  if (!stopped) {
    toast(`Could not stop ${label}. It may have already exited or changed.`)
    return
  }
  await runConfiguration(failure.configId, failure.mode)
}

/** A saved file: a running debug session then shows Restart to apply. */
export function notifySaved(folder: string, path: string): void {
  if (typeof api.debug?.fileSaved !== 'function') return
  void api.debug.fileSaved(folder, path).catch(() => undefined)
}

export async function controlSession(control: DebugControl): Promise<void> {
  const session = debugStore.session
  if (!session) return
  await api.debug.control(session.id, control).catch((error: Error) => toast(error.message))
}

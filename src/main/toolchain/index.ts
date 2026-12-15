import { execFile } from 'node:child_process'
import { access } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import type { DebugEvent, ToolchainId, ToolchainStatus } from '../../shared/debug'
import { installArtifact, MARKER, type Fetcher } from './download'
import { artifactFor, platformKey, TOOLS, type Artifact, type ToolSpec } from './manifest'

export interface ToolchainDeps {
  dir: string
  emit(event: DebugEvent): void
  fetcher?: Fetcher
  platform?: string
  arch?: string
  /** Major versions of the installed .NET runtimes; read once. */
  dotnetRuntimes?: () => Promise<number[]>
  /** Test hooks: the .NET debugger shows as missing and installs from a local fixture. */
  fakeMissing?: string | null
  fakeInstalled?: boolean
}

export interface Toolchain {
  status(id: ToolchainId): Promise<ToolchainStatus>
  all(): Promise<ToolchainStatus[]>
  install(id: ToolchainId): Promise<ToolchainStatus>
  cancel(id: ToolchainId): void
  /** The folder and entry file of an installed tool, or null. */
  location(id: ToolchainId): Promise<{ dir: string; entry: string } | null>
  /** The .NET debugger to use: SharpDbg when a .NET 10+ runtime exists, otherwise netcoredbg when the platform has it. */
  dotnetDebugger(): Promise<ToolchainId>
}

export function readDotnetRuntimes(): Promise<number[]> {
  return new Promise((done) => {
    execFile('dotnet', ['--list-runtimes'], { windowsHide: true, timeout: 8000 }, (error, stdout) => {
      if (error) return done([])
      done([...String(stdout).matchAll(/Microsoft\.NETCore\.App (\d+)\./g)].map((match) => Number(match[1])))
    })
  })
}

const exists = (path: string): Promise<boolean> => access(path).then(() => true, () => false)

export function createToolchain(deps: ToolchainDeps): Toolchain {
  const key = platformKey(deps.platform, deps.arch)
  const running = new Map<ToolchainId, { controller: AbortController; promise: Promise<ToolchainStatus> }>()
  let runtimes: Promise<number[]> | undefined

  function specOf(id: ToolchainId): { spec: ToolSpec; artifact: Artifact | null; entry: string } {
    const spec = TOOLS[id]
    const found = artifactFor(spec, key)
    if (id === 'sharpdbg' && deps.fakeMissing && found) {
      return { spec: { ...spec, version: '0.0.0-test' }, artifact: { ...found.artifact, url: pathToFileURL(resolve(deps.fakeMissing)).href, sha256: FAKE_SHA, size: FAKE_SIZE }, entry: found.entry }
    }
    return { spec, artifact: found?.artifact ?? null, entry: found?.entry ?? '' }
  }

  const dirOf = (spec: ToolSpec): string => join(deps.dir, spec.folder, spec.version)

  async function status(id: ToolchainId): Promise<ToolchainStatus> {
    const { spec, artifact } = specOf(id)
    const installed = deps.fakeInstalled && !(id === 'sharpdbg' && deps.fakeMissing) ? true : artifact ? await exists(join(dirOf(spec), MARKER)) : false
    return { id, label: spec.label, version: spec.version, sizeBytes: artifact?.size ?? 0, installed, platformSupported: artifact !== null, ...(spec.note ? { note: spec.note } : {}) }
  }

  async function install(id: ToolchainId): Promise<ToolchainStatus> {
    const active = running.get(id)
    if (active) return active.promise
    const { spec, artifact } = specOf(id)
    if (!artifact) throw new Error(`${spec.label} is not available for this platform.`)
    const controller = new AbortController()
    const send = (state: 'downloading' | 'verifying' | 'installed' | 'failed', percent: number, message?: string): void => deps.emit({ type: 'toolchain', id, state, percent, ...(message ? { message } : {}) })
    const promise = (async () => {
      try {
        send('downloading', 0)
        await installArtifact(artifact, dirOf(spec), { fetcher: deps.fetcher, signal: controller.signal, onProgress: (percent, state) => send(state, percent) })
        send('installed', 100)
        return await status(id)
      } catch (error) {
        const message = controller.signal.aborted ? 'Cancelled.' : (error as Error).message
        send('failed', 0, message)
        throw new Error(message)
      } finally {
        running.delete(id)
      }
    })()
    running.set(id, { controller, promise })
    return promise
  }

  return {
    status,
    all: () => Promise.all((Object.keys(TOOLS) as ToolchainId[]).map(status)),
    install,
    cancel: (id) => { running.get(id)?.controller.abort() },
    async location(id) {
      const { spec, entry } = specOf(id)
      if (!(await status(id)).installed) return null
      return { dir: dirOf(spec), entry: join(dirOf(spec), entry) }
    },
    async dotnetDebugger() {
      if (deps.fakeMissing || deps.fakeInstalled) return 'sharpdbg'
      runtimes ??= (deps.dotnetRuntimes ?? readDotnetRuntimes)()
      const majors = await runtimes
      const sharp = majors.some((major) => major >= 10)
      if (sharp) return 'sharpdbg'
      return artifactFor(TOOLS.netcoredbg, key) ? 'netcoredbg' : 'sharpdbg'
    }
  }
}

const FAKE_SHA = '5ec5102ffba514166706c88e43dbf9ba4a96de1e2c55d76b4639d9b24989144a'
const FAKE_SIZE = 328

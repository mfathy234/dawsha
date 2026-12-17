import { spawn } from 'node:child_process'
import { mkdir, mkdtemp, readdir, rm } from 'node:fs/promises'
import { isAbsolute, join } from 'node:path'
import type { VerifyStatus } from '../../shared/missions'
import { validVerifyCommand } from '../../shared/missions'
import { killProcessTree } from '../childProcesses'
import { GitError, OID, runGit } from './gitCli'
import { workerEnvironment } from './provider'

export const VERIFY_TIMEOUT_MS = 60_000
export const VERIFY_OUTPUT_CHARS = 16 * 1024

export interface VerifyInput {
  repo: string
  sha: string
  command: string
  rootDir: string
  signal?: AbortSignal
  timeoutMs?: number
}
export interface VerifyResult {
  status: Exclude<VerifyStatus, 'pending'>
  output: string
}

function execute(command: string, cwd: string, timeoutMs: number, signal?: AbortSignal): Promise<VerifyResult> {
  return new Promise(resolve => {
    let output = ''
    let clipped = false
    let timedOut = false
    let settled = false
    const child = spawn(command, { cwd, shell: true, env: workerEnvironment(), windowsHide: true, detached: process.platform !== 'win32' })
    const stop = () => {
      if (!child.pid || child.exitCode !== null || child.signalCode !== null) return
      if (process.platform === 'win32') killProcessTree(child.pid, () => {})
      else {
        try { process.kill(-child.pid, 'SIGKILL') } catch { child.kill('SIGKILL') }
      }
    }
    const finish = (status: VerifyResult['status'], note: string) => {
      if (settled) return
      settled = true
      clearTimeout(timer)
      signal?.removeEventListener('abort', stop)
      const text = output + (clipped ? '\n[output truncated]' : '') + (note ? '\n' + note : '')
      resolve({ status, output: text.trim() })
    }
    const timer = setTimeout(() => { timedOut = true; stop() }, timeoutMs)
    signal?.addEventListener('abort', stop, { once: true })
    const collect = (chunk: Buffer) => {
      if (output.length >= VERIFY_OUTPUT_CHARS) { clipped = true; return }
      const room = VERIFY_OUTPUT_CHARS - output.length
      const text = chunk.toString('utf8')
      if (text.length > room) clipped = true
      output += text.slice(0, room)
    }
    child.stdout.on('data', collect)
    child.stderr.on('data', collect)
    child.on('error', error => finish('error', 'Could not start the command: ' + error.message))
    child.on('close', code => {
      if (timedOut) finish('failed', 'Timed out after ' + Math.round(timeoutMs / 1000) + ' seconds.')
      else if (code === 0) finish('passed', '')
      else finish('failed', 'Exited with code ' + code + '.')
    })
  })
}

/**
 * Runs a task's verification command in a throwaway detached worktree at the worker's checkpoint.
 * `error` means the gate could not run at all (nothing was judged); `failed` means the command ran and did not pass.
 */
export async function runVerification(input: VerifyInput): Promise<VerifyResult> {
  const { repo, sha, command, rootDir } = input
  if (!isAbsolute(repo) || !isAbsolute(rootDir) || !OID.test(sha) || !validVerifyCommand(command)) {
    return { status: 'error', output: 'Invalid verification request.' }
  }
  let dir: string | undefined
  let cwd = ''
  let added = false
  try {
    await mkdir(rootDir, { recursive: true, mode: 0o700 })
    dir = await mkdtemp(join(rootDir, 'verify-'))
    cwd = join(dir, 'checkout')
    await runGit(repo, ['worktree', 'add', '--detach', cwd, sha], {}, 30_000)
    added = true
    input.signal?.throwIfAborted()
    return await execute(command, cwd, input.timeoutMs ?? VERIFY_TIMEOUT_MS, input.signal)
  } catch (error) {
    const reason = error instanceof GitError ? error.message : String(error instanceof Error ? error.message : error)
    return { status: 'error', output: 'Could not prepare a clean checkout: ' + reason }
  } finally {
    if (dir) await removeCheckout(repo, dir, cwd, added)
  }
}

const REMOVE_ATTEMPTS = 3
const REMOVE_WAIT_MS = 300
const pause = (ms: number) => new Promise<void>(resolve => setTimeout(resolve, ms))

/** Takes the throwaway checkout away: git first, a few times as a stopped process may still hold files, then by hand plus a prune so no registration is left behind. */
async function removeCheckout(repo: string, dir: string, cwd: string, added: boolean): Promise<void> {
  if (added) {
    for (let attempt = 0; attempt < REMOVE_ATTEMPTS; attempt++) {
      if (await runGit(repo, ['worktree', 'remove', '--force', cwd], {}, 30_000).then(() => true, () => false)) break
      await pause(REMOVE_WAIT_MS)
    }
  }
  await rm(dir, { recursive: true, force: true, maxRetries: REMOVE_ATTEMPTS, retryDelay: REMOVE_WAIT_MS }).catch(() => {})
  if (added) await runGit(repo, ['worktree', 'prune'], {}, 30_000).catch(() => {})
}

/** Removes verify-* folders an earlier run left behind (a crash, a locked file), and prunes the repositories' registrations of them. */
export async function sweepVerifyDirs(rootDir: string, repos: readonly string[] = []): Promise<number> {
  let names: string[]
  try { names = (await readdir(rootDir)).filter(name => name.startsWith('verify-')) } catch { return 0 }
  for (const name of names) await rm(join(rootDir, name), { recursive: true, force: true, maxRetries: REMOVE_ATTEMPTS, retryDelay: REMOVE_WAIT_MS }).catch(() => {})
  if (names.length > 0) for (const repo of repos) await runGit(repo, ['worktree', 'prune'], {}, 30_000).catch(() => {})
  return names.length
}

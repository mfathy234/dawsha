import { execFile } from 'node:child_process'
import { workerEnvironment } from './provider'

export class GitError extends Error {
  constructor(message: string, readonly stderr = '') { super(message) }
}

export const OID = /^(?:[a-f0-9]{40}|[a-f0-9]{64})$/

const FLAGS = ['--literal-pathspecs', '-c', 'core.hooksPath=' + (process.platform === 'win32' ? 'NUL' : '/dev/null'),
  '-c', 'core.fsmonitor=false', '-c', 'commit.gpgSign=false', '-c', 'core.protectNTFS=true', '-c', 'core.quotepath=false']

/** Runs git without a shell, hooks or prompts. Rejects with git's own message so callers can explain the failure. */
export function runGit(cwd: string, args: string[], env: NodeJS.ProcessEnv = {}, timeout = 60_000): Promise<string> {
  return new Promise((resolve, reject) => {
    execFile('git', [...FLAGS, ...args], {
      cwd, timeout, maxBuffer: 8 * 1024 * 1024, encoding: 'utf8', windowsHide: true,
      env: { ...workerEnvironment(), GIT_TERMINAL_PROMPT: '0', GIT_NO_REPLACE_OBJECTS: '1', GIT_NO_LAZY_FETCH: '1', ...env }
    }, (error, stdout, stderr) => {
      if (error) return reject(new GitError(String(stderr || error.message).trim().slice(0, 600), String(stderr)))
      resolve(stdout)
    })
  })
}

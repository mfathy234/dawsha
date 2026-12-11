import { execFile } from 'node:child_process'
import { extname, join } from 'node:path'
import { platformExecutableDirs, resolveExecutable } from '../executables'
import type { GhRun } from '../ghRunner'

export const TOKEN_ARGS = ['account', 'get-access-token', '--resource', '499b84ac-1321-427f-aa17-267ca6975798', '--query', 'accessToken', '-o', 'tsv'] as const
export type AzureRunner = (args: readonly string[]) => Promise<GhRun>

export const runAzure: AzureRunner = async args => {
  const windows = process.platform === 'win32'
  const locations = windows ? [process.env.ProgramFiles, process.env['ProgramFiles(x86)']].flatMap(base => base ? [join(base, 'Microsoft SDKs', 'Azure', 'CLI2', 'wbin')] : []) : []
  const file = resolveExecutable('az', [...platformExecutableDirs(), ...locations])
  if (!file) return { ok: false, missing: true, stdout: '', message: '' }
  const batch = windows && /\.(cmd|bat)$/i.test(extname(file))
  if (batch && (args !== TOKEN_ARGS || /["%\r\n]/.test(file))) return { ok: false, missing: false, stdout: '', message: '' }
  const target = batch ? process.env.ComSpec || 'cmd.exe' : file
  const argv = batch ? ['/d', '/s', '/c', `""${file}" ${TOKEN_ARGS.join(' ')}"`] : [...args]
  return new Promise(resolve => {
    execFile(target, argv, { windowsHide: true, windowsVerbatimArguments: batch, timeout: 30_000, maxBuffer: 1024 * 1024 }, (error, stdout, stderr) => {
      resolve({ ok: !error, missing: (error as NodeJS.ErrnoException | null)?.code === 'ENOENT', stdout, message: stderr })
    })
  })
}

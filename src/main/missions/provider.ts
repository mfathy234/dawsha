import { spawn } from 'node:child_process'
import { delimiter, isAbsolute } from 'node:path'
import { modelFits } from '../../shared/missionWorkers'
import type { Worker } from '../../shared/missions'
import { codexHome, locateCodexBinary, npmClaudeProgram } from '../agentLaunch'
import { killProcessTree } from '../childProcesses'
import { locateAgy } from '../agyInstall'
import { claudeFallbackDirs, platformExecutableDirs, resolveExecutable } from '../executables'

export class QuotaError extends Error {}

const AGY_PROMPT_MAX = 30_000

export function workerArgs(worker:Worker): string[] {
  const model = worker.model ?? ''
  if (model && (!modelFits(worker.provider,model) || !/^[a-z0-9][a-z0-9._-]*$/i.test(model))) {
    throw new Error('Invalid mission model.')
  }
  const choice = model ? ['--model',model] : []
  if (worker.provider === 'claude') {
    return ['--print','--safe-mode','--strict-mcp-config','--tools','','--disable-slash-commands',
      '--no-session-persistence','--output-format','text',...choice]
  }
  if (worker.provider === 'agy') {
    return ['--output-format','text','--mode','plan','--sandbox','--disable-slash-commands','--no-server',...choice]
  }
  if (worker.provider !== 'codex') throw new Error('Unsupported worker.')
  return ['exec','--skip-git-repo-check','--ignore-user-config','--ephemeral','--sandbox','read-only',
    '--disable','shell_tool','--disable','unified_exec','--disable','apps','--disable','hooks',
    '--disable','multi_agent','--disable','multi_agent_v2','-c','web_search="disabled"',
    '-c','forced_login_method="chatgpt"',...choice,'-']
}

// Pass only the OS/session values needed for the installed, signed-in CLI.
// Never forward API keys, shell init scripts, project settings or Git variables.
export function workerEnvironment(): NodeJS.ProcessEnv {
  const env:NodeJS.ProcessEnv = {}
  for (const name of ['PATH','HOME','USER','USERPROFILE','USERNAME','APPDATA','LOCALAPPDATA','SystemRoot',
    'LANG','LC_ALL','TEMP','TMP','TMPDIR','XDG_RUNTIME_DIR','DBUS_SESSION_BUS_ADDRESS','CODEX_HOME','CLAUDE_CONFIG_DIR']) {
    if (process.env[name]) env[name] = process.env[name]
  }
  env.CODEX_HOME = codexHome()
  if (process.env.DAWSHA_CLAUDE_HOME) env.CLAUDE_CONFIG_DIR = process.env.DAWSHA_CLAUDE_HOME
  return env
}

function workerBinary(worker:Worker) {
  if (worker.provider === 'agy') {
    const found = locateAgy(process.platform,process.env)
    if (!found) throw new Error('Install the Antigravity CLI.')
    return found.file
  }
  const windows = process.platform === 'win32'
  const paths = (process.env.PATH ?? '').split(delimiter).filter(p => isAbsolute(p))
  const claude = worker.provider === 'claude'
  const direct = resolveExecutable(worker.provider + (windows ? '.exe' : ''),claude ? claudeFallbackDirs() : platformExecutableDirs())
  const file = direct ?? (windows ? (claude ? npmClaudeProgram(paths) : locateCodexBinary(paths)) : null)
  if (!file || !isAbsolute(file)) throw new Error('Install the native worker CLI.')
  return file
}

export async function callProvider(worker:Worker, prompt:string, cwd:string, signal:AbortSignal): Promise<string> {
  signal.throwIfAborted()
  if (worker.provider === 'agy' && prompt.length > AGY_PROMPT_MAX) throw new Error('This task is too long for the Antigravity worker.')
  const args = worker.provider === 'agy' ? ['--print',prompt,...workerArgs(worker)] : workerArgs(worker)
  const child = spawn(workerBinary(worker),args,{
    cwd, windowsHide:true, env:workerEnvironment(), detached:process.platform !== 'win32'
  })
  return new Promise((resolve,reject) => {
    let output = ''
    let diagnostics = ''
    let stopped = false
    const stop = () => {
      if (stopped) return
      stopped = true
      if (!child.pid || child.exitCode !== null || child.signalCode !== null) return
      if (process.platform === 'win32') killProcessTree(child.pid,() => {})
      else {
        try { process.kill(-child.pid,'SIGKILL') } catch { child.kill('SIGKILL') }
      }
      if (!child.killed) child.kill()
    }
    const timeout = setTimeout(stop,15*60_000)
    signal.addEventListener('abort',stop,{once:true})
    child.stdout.setEncoding('utf8').on('data',(s:string) => {
      if (stopped) return
      output += s
      if (output.length > 300_000) stop()
    })
    child.stderr.setEncoding('utf8').on('data',(s:string) => { diagnostics = (diagnostics + s).slice(-4096) })
    child.once('error',stop)
    child.once('close',code => {
      clearTimeout(timeout)
      signal.removeEventListener('abort',stop)
      if (stopped || signal.aborted) reject(new Error('Stopped worker.'))
      else if (code === 0) resolve(output)
      else if (/quota exceeded|rate.limit|usage limit|out of extra usage|too many requests|limit reached/i.test(diagnostics + output)) {
        reject(new QuotaError())
      } else reject(new Error('Worker did not complete.'))
    })
    child.stdin.on('error',stop)
    child.stdin.end(worker.provider === 'agy' ? undefined : prompt)
  })
}

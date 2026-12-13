import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { agentLabel, agentOf, nextAgent, sessionLabel } from '../../src/shared/agents'
import { agentArgs, claudeCommand, launchSpec, locateCodexBinary, npmShimProgram, shellArgs, shellCommand, type ClaudeLookup, type LaunchSpec } from '../../src/main/agentLaunch'
import type { SpawnRequest } from '../../src/shared/types'

const request = (patch: Partial<SpawnRequest>): SpawnRequest => ({
  id: 't',
  agent: 'codex',
  cwd: process.cwd(),
  resume: false,
  cols: 80,
  rows: 24,
  ...patch
})

describe('agent helpers', () => {
  it('resolves a project default and falls back to claude', () => {
    expect(agentOf({ defaultAgent: 'codex' })).toBe('codex')
    expect(agentOf({ defaultAgent: 'claude' })).toBe('claude')
    expect(agentOf(undefined)).toBe('claude')
    expect(nextAgent('claude')).toBe('codex')
    expect(nextAgent('codex')).toBe('claude')
  })

  it('labels agents', () => {
    expect(agentLabel('claude')).toBe('Claude Code')
    expect(sessionLabel('codex')).toBe('Codex session')
    expect(sessionLabel('shell')).toBe('Shell')
  })
})

describe('agentArgs', () => {
  it('claude continues, codex resumes a specific session id, never a bare resume', () => {
    expect(agentArgs({ agent: 'claude', resume: true }, false)).toEqual(['--continue'])
    expect(agentArgs({ agent: 'codex', resume: true, sessionId: 'abc' }, false)).toEqual(['resume', 'abc'])
    expect(agentArgs({ agent: 'codex', resume: true }, false)).toEqual([])
    expect(agentArgs({ agent: 'claude', resume: true, sessionId: 'abc' }, false)).toEqual(['-r', 'abc'])
    expect(agentArgs({ agent: 'codex', resume: false, sessionId: 'abc' }, false)).toEqual([])
  })

  it('adds the full-access flag of each agent only when asked, after a codex resume subcommand', () => {
    expect(agentArgs({ agent: 'claude', resume: false, fullAccess: true }, false)).toEqual(['--dangerously-skip-permissions'])
    expect(agentArgs({ agent: 'claude', resume: true, sessionId: 'abc', fullAccess: true }, false)).toEqual([
      '--dangerously-skip-permissions',
      '-r',
      'abc'
    ])
    expect(agentArgs({ agent: 'codex', resume: false, fullAccess: true }, false)).toEqual([
      '--dangerously-bypass-approvals-and-sandbox'
    ])
    expect(agentArgs({ agent: 'codex', resume: true, sessionId: 'abc', fullAccess: true }, false)).toEqual([
      'resume',
      'abc',
      '--dangerously-bypass-approvals-and-sandbox'
    ])
    expect(agentArgs({ agent: 'codex', resume: false, fullAccess: false }, false)).toEqual([])
    expect(agentArgs({ agent: 'shell', resume: false, fullAccess: true }, false)).toEqual([])
    expect(agentArgs({ agent: 'claude', resume: false, fullAccess: true }, true)).toEqual([])
  })

  it('adds nothing when the command is overridden', () => {
    expect(agentArgs({ agent: 'claude', resume: true }, true)).toEqual([])
    expect(agentArgs({ agent: 'codex', resume: true, sessionId: 'abc' }, true)).toEqual([])
  })
})

describe('locateCodexBinary', () => {
  const root = mkdtempSync(join(tmpdir(), 'cg-npm-'))
  const vendor = ['@openai', 'codex-win32-x64', 'vendor', 'x86_64-pc-windows-msvc', 'bin']

  it('finds the native binary under the npm package next to codex.cmd', () => {
    const dir = join(root, 'nested')
    const bin = join(dir, 'node_modules', '@openai', 'codex', 'node_modules', ...vendor)
    mkdirSync(bin, { recursive: true })
    writeFileSync(join(dir, 'codex.cmd'), '', 'utf8')
    writeFileSync(join(bin, 'codex.exe'), '', 'utf8')
    expect(locateCodexBinary(['C:\\nowhere', dir])).toBe(join(bin, 'codex.exe'))
  })

  it('finds a hoisted layout and returns null when nothing matches', () => {
    const dir = join(root, 'hoisted')
    const bin = join(dir, 'node_modules', ...vendor)
    mkdirSync(bin, { recursive: true })
    writeFileSync(join(dir, 'codex.cmd'), '', 'utf8')
    writeFileSync(join(bin, 'codex.exe'), '', 'utf8')
    expect(locateCodexBinary([dir])).toBe(join(bin, 'codex.exe'))
    expect(locateCodexBinary([join(root, 'empty')])).toBeNull()
  })
})

describe('launchSpec', () => {
  const saved = { ...process.env }
  afterEach(() => {
    process.env = { ...saved }
  })

  it('uses DAWSHA_CODEX_COMMAND for codex without resume args', () => {
    process.env.DAWSHA_CODEX_COMMAND = process.execPath
    const spec = launchSpec(request({ resume: true, sessionId: 'abc' }))
    expect(spec).toEqual({ file: process.execPath, args: [] })
  })

  it('keeps the claude and codex overrides independent', () => {
    process.env.DAWSHA_CLAUDE_COMMAND = process.execPath
    process.env.DAWSHA_CODEX_COMMAND = 'C:\\definitely\\missing\\codex.exe'
    expect(launchSpec(request({ agent: 'claude', resume: true }))).toEqual({ file: process.execPath, args: [] })
    expect(launchSpec(request({ agent: 'codex' }))).toContain('Could not find')
  })

  it('puts attached MCP args before the session flags and the prompt, and skips them for a custom command', () => {
    process.env.DAWSHA_CODEX_COMMAND = process.execPath
    expect(launchSpec(request({ agent: 'codex' }), undefined, undefined, ['-c', 'x=1'])).toEqual({ file: process.execPath, args: [] })
    delete process.env.DAWSHA_CLAUDE_COMMAND
    process.env.DAWSHA_CLAUDE_COMMAND = ''
    const spec = launchSpec(request({ agent: 'claude', resume: true, sessionId: 's1', prompt: 'hi' }), undefined, { resolve: () => process.execPath, npmProgram: () => null }, ['--mcp-config=f.json'])
    expect(spec).toEqual({ file: process.execPath, args: ['--mcp-config=f.json', '-r', 's1', 'hi'] })
  })

  it('appends the initial prompt after the agent arguments, even for overridden commands', () => {
    process.env.DAWSHA_CLAUDE_COMMAND = process.execPath
    process.env.DAWSHA_CODEX_COMMAND = process.execPath
    process.env.DAWSHA_CODEX_ARGS = '["--flag"]'
    const prompt = 'Why does the "login" test fail?\nSecond line'
    expect(launchSpec(request({ agent: 'claude', prompt }))).toEqual({ file: process.execPath, args: [prompt] })
    expect(launchSpec(request({ agent: 'codex', prompt }))).toEqual({ file: process.execPath, args: ['--flag', prompt] })
  })

  it('never adds a prompt to a shell tab', () => {
    process.env.DAWSHA_SHELL = process.execPath
    expect(launchSpec(request({ agent: 'shell', prompt: 'ignored' }), 'win32')).toEqual({ file: process.execPath, args: [] })
  })

  it('refuses a prompt for an agent that can only be started through a .cmd shim', () => {
    const dir = mkdtempSync(join(tmpdir(), 'cg-codex-shim-'))
    writeFileSync(join(dir, 'codex.cmd'), '', 'utf8')
    delete process.env.DAWSHA_CODEX_COMMAND
    process.env.PATH = dir
    process.env.ComSpec = 'C:\\Windows\\System32\\cmd.exe'
    expect(launchSpec(request({ agent: 'codex', prompt: 'a & b' }), 'win32')).toContain('.cmd shim')
    expect(typeof launchSpec(request({ agent: 'codex' }), 'win32')).toBe('object')
  })

  it('splits DAWSHA_CODEX_ARGS', () => {
    process.env.DAWSHA_CODEX_COMMAND = process.execPath
    process.env.DAWSHA_CODEX_ARGS = '["--flag","two words"]'
    expect(launchSpec(request({}))).toEqual({ file: process.execPath, args: ['--flag', 'two words'] })
  })

  it('uses macOS executable names and finds extensionless Codex commands', () => {
    const dir = mkdtempSync(join(tmpdir(), 'dawsha-macos-tools-'))
    writeFileSync(join(dir, 'codex'), '', 'utf8')
    delete process.env.DAWSHA_CODEX_COMMAND
    process.env.PATH = dir

    expect(claudeCommand('darwin')).toBe('claude')
    expect(launchSpec(request({ agent: 'codex' }), 'darwin')).toEqual({ file: join(dir, 'codex'), args: [] })
  })
})

describe('claude through an npm .cmd shim', () => {
  const saved = { ...process.env }
  const shim = 'C:\\npm\\claude.cmd'
  const attack = '" & calc & "'
  const cli = 'C:\\npm\\node_modules\\@anthropic-ai\\claude-code\\cli.js'
  const crewLaunch = { instructions: attack, model: '', effort: '' as const, permissions: 'ask' as const, startup: 'usual' as const }
  const lookup = (program: LaunchSpec | null): ClaudeLookup => ({ resolve: () => shim, npmProgram: () => program })
  const refusal = 'Claude is installed through an npm .cmd shim; Dawsha can\'t pass agent instructions safely. Reinstall Claude Code with the native installer.'
  beforeEach(() => {
    delete process.env.DAWSHA_CLAUDE_COMMAND
    delete process.env.DAWSHA_CLAUDE_ARGS
  })
  afterEach(() => {
    process.env = { ...saved }
  })

  it('runs the real program with node and cli.js, keeping a prompt with quotes and & as one argument', () => {
    const spec = launchSpec(request({ agent: 'claude', prompt: attack }), 'win32', lookup({ file: 'C:\\node\\node.exe', args: [cli] }))
    expect(spec).toEqual({ file: 'C:\\node\\node.exe', args: [cli, attack] })
  })

  it('keeps crew instructions out of any cmd.exe or .cmd command line', () => {
    const spec = launchSpec(request({ agent: 'claude', crew: crewLaunch }), 'win32', lookup({ file: 'C:\\node\\node.exe', args: [cli] }))
    if (typeof spec === 'string') throw new Error(spec)
    expect(spec.file).not.toMatch(/\.(cmd|bat)$/i)
    expect(spec.file).not.toMatch(/cmd(\.exe)?$/i)
    expect(spec.args).toEqual([cli, '--append-system-prompt', attack])
  })

  it('refuses a prompt or crew instructions when no real program is found behind the shim', () => {
    expect(launchSpec(request({ agent: 'claude', prompt: attack }), 'win32', lookup(null))).toBe(refusal)
    expect(launchSpec(request({ agent: 'claude', crew: crewLaunch }), 'win32', lookup(null))).toBe(refusal)
  })

  it('still starts the shim when nothing is sent to it', () => {
    expect(launchSpec(request({ agent: 'claude' }), 'win32', lookup(null))).toEqual({ file: shim, args: [] })
  })

  it('finds cli.js or the native binary inside an npm prefix', () => {
    const prefix = mkdtempSync(join(tmpdir(), 'dawsha-npm-claude-'))
    const pkg = join(prefix, 'node_modules', '@anthropic-ai', 'claude-code')
    mkdirSync(pkg, { recursive: true })
    writeFileSync(join(prefix, 'claude.cmd'), '', 'utf8')
    writeFileSync(join(prefix, 'node.exe'), '', 'utf8')
    writeFileSync(join(pkg, 'cli.js'), '', 'utf8')
    const resolved = { resolve: () => join(prefix, 'claude.cmd'), npmProgram: npmShimProgram }
    expect(launchSpec(request({ agent: 'claude', prompt: attack }), 'win32', resolved)).toEqual({
      file: join(prefix, 'node.exe'),
      args: [join(pkg, 'cli.js'), attack]
    })
    rmSync(join(pkg, 'cli.js'))
    mkdirSync(join(pkg, 'bin'), { recursive: true })
    writeFileSync(join(pkg, 'bin', 'claude.exe'), '', 'utf8')
    expect(launchSpec(request({ agent: 'claude', prompt: attack }), 'win32', resolved)).toEqual({ file: join(pkg, 'bin', 'claude.exe'), args: [attack] })
    rmSync(join(pkg, 'bin'), { recursive: true, force: true })
    expect(launchSpec(request({ agent: 'claude', prompt: attack }), 'win32', resolved)).toBe(refusal)
    rmSync(prefix, { recursive: true, force: true })
  })
})

describe('shellArgs', () => {
  it('selects the Linux login shell, with a bash fallback and explicit override', () => {
    expect(shellCommand('linux', {})).toBe('/bin/bash')
    expect(shellCommand('linux', { SHELL: '/bin/zsh' })).toBe('/bin/zsh')
    expect(shellCommand('linux', { SHELL: '/bin/zsh', DAWSHA_SHELL: '/bin/fish' })).toBe('/bin/fish')
    expect(shellArgs('/bin/bash', 'npm -v', 'linux')).toEqual(['-lc', 'npm -v'])
  })
  it('opens a plain interactive shell without a command', () => {
    delete process.env.DAWSHA_SHELL
    expect(shellArgs('pwsh.exe', undefined, 'win32')).toEqual(['-NoLogo'])
  })

  it('runs a one-shot command with the right switches per shell', () => {
    expect(shellArgs('pwsh.exe', 'npm -v', 'win32')).toEqual(['-NoLogo', '-Command', 'npm -v'])
    expect(shellArgs('cmd.exe', 'npm -v')).toEqual(['/d', '/s', '/c', 'npm -v'])
    expect(shellArgs(['C:', 'Windows', 'System32', 'cmd.exe'].join(String.fromCharCode(92)), 'npm -v')[0]).toBe('/d')
  })

  it('selects zsh and login-shell arguments on macOS', () => {
    delete process.env.DAWSHA_SHELL
    expect(shellCommand('darwin', { SHELL: '/bin/zsh' })).toBe('/bin/zsh')
    expect(shellArgs('/bin/zsh', undefined, 'darwin')).toEqual(['-l'])
    expect(shellArgs('/bin/zsh', 'npm -v', 'darwin')).toEqual(['-lc', 'npm -v'])
  })
})

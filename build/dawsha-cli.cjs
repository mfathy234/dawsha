'use strict'

const net = require('node:net')
const os = require('node:os')
const path = require('node:path')
const { spawn } = require('node:child_process')
const readline = require('node:readline')

const START_WAIT_MS = 30000
const RETRY_MS = 250

function pipePath() {
  if (process.env.DAWSHA_PIPE) return process.env.DAWSHA_PIPE
  const user = (process.env.USERNAME || process.env.USER || os.userInfo().username || 'user').replace(/[^A-Za-z0-9_.-]/g, '_')
  if (process.platform === 'win32') return '\\\\.\\pipe\\dawsha-' + user
  return path.join(process.env.XDG_RUNTIME_DIR || os.tmpdir(), 'dawsha-' + user + '.sock')
}

function send(request) {
  return new Promise((resolve, reject) => {
    const socket = net.connect(pipePath())
    let buffer = ''
    socket.setEncoding('utf8')
    socket.on('connect', () => socket.write(JSON.stringify(request) + '\n'))
    socket.on('data', (chunk) => {
      buffer += chunk
    })
    socket.on('end', () => {
      try {
        resolve(JSON.parse(buffer))
      } catch {
        reject(new Error('Dawsha sent an unreadable answer.'))
      }
    })
    socket.on('error', reject)
  })
}

function startApp() {
  const env = { ...process.env }
  delete env.ELECTRON_RUN_AS_NODE
  const extra = process.env.DAWSHA_APP_ARGS ? JSON.parse(process.env.DAWSHA_APP_ARGS) : []
  const child = spawn(process.env.DAWSHA_EXE || process.execPath, extra, {
    detached: true,
    stdio: 'ignore',
    env
  })
  child.unref()
}

const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

async function answer(request) {
  try {
    return await send(request)
  } catch {
    startApp()
  }
  const deadline = Date.now() + START_WAIT_MS
  while (Date.now() < deadline) {
    await wait(RETRY_MS)
    try {
      return await send(request)
    } catch {
      continue
    }
  }
  return { ok: false, exit: 1, out: 'dawsha: Dawsha did not start in time.' }
}

function paneCredentials() {
  const id = process.env.DAWSHA_PANE_ID
  const token = process.env.DAWSHA_PANE_TOKEN
  return id && token ? { id, token } : undefined
}

const args = process.argv.slice(2)
const isAgentCommand = args[0] === 'agent' || args[0] === 'http'
const tty = Boolean(process.stdout.isTTY)

if (args[0] === '--http-mcp') {
  startHttpMcp()
} else answer({
  args,
  cwd: process.cwd(),
  leadGoal: process.env.DAWSHA_CREW_GOAL || undefined,
  pane: isAgentCommand ? paneCredentials() : undefined,
  tty: isAgentCommand ? tty : undefined
}).then((reply) => {
  // Agent commands answer in JSON for the program that runs them, so even an error goes to stdout there.
  const stream = reply.ok || (isAgentCommand && !tty) ? process.stdout : process.stderr
  if (reply.out) stream.write(reply.out + '\n')
  process.exitCode = reply.exit
})

function httpTools() {
  const string = { type: 'string' }
  const env = { env: string }
  const variables = { type: 'object', additionalProperties: string }
  const tool = (name, description, properties, required = []) => ({ name, description, inputSchema: { type: 'object', properties, required, additionalProperties: false } })
  return [
    tool('http_list', 'List saved HTTP request paths in this pane workspace.', {}),
    tool('http_envs', 'List environments and variable names, without their values.', {}),
    tool('http_run_request', 'Run a saved request; writes may wait for human approval.', { path: string, ...env, variables }, ['path']),
    tool('http_send', 'Send a curl command or METHOD URL; writes may wait for human approval.', { request: string, ...env, headers: { type: 'array', items: string }, data: string, variables }, ['request']),
    tool('http_last_response', 'Read recent masked responses sent by this pane (bodies capped at 20 KB).', { count: { type: 'integer', minimum: 1, maximum: 100 } }),
    tool('http_run_collection', 'Run a collection or folder through the HTTP runner.', { path: string, ...env, iterations: { type: 'integer', minimum: 1, maximum: 10000 }, dataFile: string }, ['path']),
    tool('http_mock', 'List, start or stop local mock servers; changes may need approval.', { action: { enum: ['list', 'start', 'stop'] }, id: string }, ['action'])
  ]
}

function toolArgs(name, input) {
  const args = {
    http_list: ['list'], http_envs: ['envs'], http_run_request: ['run', input.path], http_send: ['send', input.request],
    http_last_response: ['last', String(input.count || 1)], http_run_collection: ['runner', input.path],
    http_mock: ['mock', input.action, ...(input.id ? [input.id] : [])]
  }[name]
  if (!args || args.some(value => typeof value !== 'string' || value.length === 0)) throw new Error('Unknown tool or missing required arguments.')
  if (input.env) args.push('--env', input.env)
  if (input.iterations !== undefined) args.push('--iterations', String(input.iterations))
  if (input.dataFile) args.push('--data', input.dataFile)
  if (input.data !== undefined) args.push('--data', input.data)
  for (const header of input.headers || []) args.push('--header', header)
  for (const [key, value] of Object.entries(input.variables || {})) args.push('--var', `${key}=${value}`)
  return ['http', ...args]
}

/** MCP uses exactly the CLI pipe and pane credentials; it cannot gain access from a global config entry alone. */
function startHttpMcp() {
  const lines = readline.createInterface({ input: process.stdin, crlfDelay: Infinity })
  const write = value => process.stdout.write(JSON.stringify(value) + '\n')
  lines.on('line', async line => {
    let request
    try {
      if (Buffer.byteLength(line) > 64 * 1024) throw new Error('Request too large.')
      request = JSON.parse(line)
      if (request.id === undefined) return
      let result
      if (request.method === 'initialize') result = { protocolVersion: request.params?.protocolVersion || '2024-11-05', capabilities: { tools: {} }, serverInfo: { name: 'dawsha-http', version: '1.0.0' } }
      else if (request.method === 'ping') result = {}
      else if (request.method === 'tools/list') result = { tools: httpTools() }
      else if (request.method === 'tools/call') {
        const reply = await send({ args: toolArgs(request.params?.name, request.params?.arguments || {}), cwd: process.cwd(), pane: paneCredentials(), tty: false })
        result = { content: [{ type: 'text', text: reply.out }], isError: !reply.ok }
      } else return write({ jsonrpc: '2.0', id: request.id, error: { code: -32601, message: 'Method not found.' } })
      write({ jsonrpc: '2.0', id: request.id, result })
    } catch (error) {
      write({ jsonrpc: '2.0', id: request?.id ?? null, error: { code: -32602, message: error.message || 'Invalid MCP request.' } })
    }
  })
}

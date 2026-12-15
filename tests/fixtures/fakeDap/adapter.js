/*
 * Scripted fake DAP adapter (plain Node). Usage: node adapter.js [--port N] [--script file.json] [--hit-on-line N] [--hit-file path]
 * Speaks DAP over stdio, or over TCP (one independent peer per connection) with --port. After configurationDone the debuggee "runs" and prints
 * "Fake app started" on stdout. It stops (reason "breakpoint", thread 1) when: the launch args hold stopAfterMs; the file given by --hit-file
 * (default <os.tmpdir>/dawsha-fake-hit) appears (it is deleted, then the stop is on the first set breakpoint line, else line 10); or a breakpoint is
 * set on the --hit-on-line line (checked at configurationDone). A condition of "false" never stops. Stack: 25 frames, top "OrdersController.Get"
 * in <launch cwd or process cwd>/src/Program.cs at the current line, deeper frames "Caller N" at line 10+N; stackTrace honours startFrame/levels
 * and reports totalFrames 25. Scopes Locals (ref 1) and Globals (ref 2). Locals: 150 variables v0..v149 (v3 is object "order", ref 3 with Id, Total
 * and Lines; v7 holds a 5000 character string). next/stepIn/stepOut answer, move the top frame down one line and stop again (reason "step");
 * continue resumes; pause stops (reason "pause"). evaluate: "1+1" is "2", "throw" fails with "boom", anything else echoes the expression.
 * setBreakpoints verifies every line up to script.lineCount (default 200) and echoes condition, hit count and log message in "message".
 * Launch args: {stopAfterMs, stopOnEntry, terminateAfterMs, fail}. script.json: {frames, lineCount, childSessions}; with childSessions the first
 * (parent) peer sends one startDebugging reverse request after configurationDone and a peer that then attaches with configuration.__child is the
 * debuggee. The adapter exits on disconnect over stdio. Exception filters offered: all, uncaught (default).
 */
const fs = require('fs')
const net = require('net')
const os = require('os')
const path = require('path')

const argv = process.argv.slice(2)
const option = (name) => { const at = argv.indexOf(name); return at >= 0 ? argv[at + 1] : undefined }
const script = option('--script') ? JSON.parse(fs.readFileSync(option('--script'), 'utf8')) : {}
const hitOnLine = option('--hit-on-line') ? Number(option('--hit-on-line')) : null
const hitFile = option('--hit-file') || path.join(os.tmpdir(), 'dawsha-fake-hit')
const FRAMES = script.frames || 25
const LINES = script.lineCount || 200

function peer(write, close) {
  let seq = 1
  const state = { role: 'main', args: {}, breakpoints: {}, running: false, line: 10, watcher: null, parentOfChild: false }
  const send = (message) => write(Buffer.concat([Buffer.from(`Content-Length: ${Buffer.byteLength(JSON.stringify({ ...message, seq }))}\r\n\r\n`), Buffer.from(JSON.stringify({ ...message, seq: seq++ }))]))
  const event = (name, body) => send({ type: 'event', event: name, body })
  const respond = (request, body, error) => send({ type: 'response', request_seq: request.seq, command: request.command, success: !error, ...(error ? { message: error } : { body: body || {} }) })

  function stop(reason) {
    state.running = false
    event('stopped', { reason, threadId: 1, allThreadsStopped: true })
  }
  function firstBreakLine() {
    const lines = Object.values(state.breakpoints).flat().filter((bp) => bp.condition !== 'false').map((bp) => bp.line)
    return lines.length ? Math.min(...lines) : 10
  }
  function arm() {
    if (state.role === 'main' && script.childSessions) return
    state.running = true
    event('output', { category: 'stdout', output: 'Fake app started\n' })
    if (state.args.stopOnEntry) { state.line = 1; stop('entry') }
    if (state.args.stopAfterMs) setTimeout(() => { if (state.running) { state.line = firstBreakLine(); stop('breakpoint') } }, state.args.stopAfterMs)
    if (state.args.terminateAfterMs) setTimeout(() => { event('exited', { exitCode: 0 }); event('terminated', {}) }, state.args.terminateAfterMs)
    if (hitOnLine && Object.values(state.breakpoints).flat().some((bp) => bp.line === hitOnLine && bp.condition !== 'false')) { state.line = hitOnLine; setTimeout(() => stop('breakpoint'), 20) }
    state.watcher = setInterval(() => {
      if (!state.running || !fs.existsSync(hitFile)) return
      try { fs.unlinkSync(hitFile) } catch { return }
      state.line = firstBreakLine()
      stop('breakpoint')
    }, 50)
  }
  const file = () => path.join(state.args.cwd || process.cwd(), 'src', 'Program.cs')
  const locals = () => Array.from({ length: 150 }, (_, i) => i === 3 ? { name: 'order', value: 'Order { Id = 7 }', type: 'Order', variablesReference: 3 } : i === 7 ? { name: 'big', value: 'x'.repeat(5000), type: 'string', variablesReference: 0 } : { name: `v${i}`, value: String(i), type: 'int', variablesReference: 0 })

  function handle(request) {
    const a = request.arguments || {}
    switch (request.command) {
      case 'initialize':
        respond(request, { supportsConfigurationDoneRequest: true, supportsConditionalBreakpoints: true, supportsHitConditionalBreakpoints: true, supportsLogPoints: true, supportsEvaluateForHovers: true, exceptionBreakpointFilters: [{ filter: 'all', label: 'All exceptions' }, { filter: 'uncaught', label: 'Uncaught exceptions', default: true }] })
        event('initialized')
        break
      case 'launch':
      case 'attach':
        state.args = a
        if (a.__child) state.role = 'child'
        if (a.fail) return respond(request, null, String(a.fail))
        respond(request)
        break
      case 'setBreakpoints': {
        const list = a.breakpoints || []
        state.breakpoints[a.source.path] = list
        respond(request, { breakpoints: list.map((bp) => ({ verified: bp.line <= LINES, line: bp.line, ...(bp.line > LINES ? { message: 'Line is outside the file' } : bp.condition || bp.hitCondition || bp.logMessage ? { message: [bp.condition && `condition: ${bp.condition}`, bp.hitCondition && `hit: ${bp.hitCondition}`, bp.logMessage && `log: ${bp.logMessage}`].filter(Boolean).join(', ') } : {}) })) })
        break
      }
      case 'setExceptionBreakpoints': respond(request); break
      case 'configurationDone':
        respond(request)
        if (state.role === 'main' && script.childSessions) setTimeout(() => send({ type: 'request', command: 'startDebugging', arguments: { request: 'attach', configuration: { ...state.args, __child: true } } }), 10)
        arm()
        break
      case 'threads': respond(request, { threads: [{ id: 1, name: 'main' }] }); break
      case 'stackTrace': {
        const start = a.startFrame || 0
        const count = a.levels || FRAMES
        const frames = []
        for (let i = start; i < Math.min(FRAMES, start + count); i++) frames.push({ id: 100 + i, name: i === 0 ? 'OrdersController.Get' : `Caller ${i}`, source: { path: file() }, line: i === 0 ? state.line : 10 + i, column: 1 })
        respond(request, { stackFrames: frames, totalFrames: FRAMES })
        break
      }
      case 'scopes': respond(request, { scopes: [{ name: 'Locals', variablesReference: 1, expensive: false }, { name: 'Globals', variablesReference: 2, expensive: true }] }); break
      case 'variables': {
        const all = a.variablesReference === 1 ? locals() : a.variablesReference === 2 ? [{ name: 'Environment', value: 'Development', variablesReference: 0 }, { name: 'Version', value: '1.0', variablesReference: 0 }] : a.variablesReference === 3 ? [{ name: 'Id', value: '7', type: 'int', variablesReference: 0 }, { name: 'Total', value: '81.5', type: 'decimal', variablesReference: 0 }, { name: 'Lines', value: 'List<Line> (3)', type: 'List', variablesReference: 0 }] : []
        const start = a.start || 0
        respond(request, { variables: a.count ? all.slice(start, start + a.count) : all.slice(start) })
        break
      }
      case 'evaluate':
        if (a.expression === 'throw') return respond(request, null, 'boom')
        respond(request, { result: a.expression === '1+1' ? '2' : a.expression, type: 'string', variablesReference: 0 })
        break
      case 'next': case 'stepIn': case 'stepOut':
        respond(request)
        state.line += 1
        setTimeout(() => stop('step'), 10)
        break
      case 'continue': state.running = true; respond(request, { allThreadsContinued: true }); break
      case 'pause': respond(request); stop('pause'); break
      case 'disconnect':
        respond(request)
        clearInterval(state.watcher)
        setTimeout(close, 20)
        break
      default: respond(request, null, `${request.command} is not supported`)
    }
  }

  let buffer = Buffer.alloc(0)
  return {
    data(chunk) {
      buffer = Buffer.concat([buffer, chunk])
      for (;;) {
        const end = buffer.indexOf('\r\n\r\n')
        if (end < 0) return
        const length = Number(/Content-Length: (\d+)/i.exec(buffer.subarray(0, end).toString())[1])
        if (buffer.length < end + 4 + length) return
        const body = JSON.parse(buffer.subarray(end + 4, end + 4 + length).toString())
        buffer = buffer.subarray(end + 4 + length)
        if (body.type === 'request') handle(body)
      }
    },
    end() { clearInterval(state.watcher) }
  }
}

if (option('--port')) {
  const server = net.createServer((socket) => {
    const p = peer((buf) => socket.write(buf), () => socket.end())
    socket.on('data', p.data)
    socket.on('close', p.end)
    socket.on('error', () => {})
  })
  server.listen(Number(option('--port')), '127.0.0.1', () => console.log(`Listening on port ${server.address().port}`))
} else {
  const p = peer((buf) => process.stdout.write(buf), () => process.exit(0))
  process.stdin.on('data', p.data)
  process.stdin.on('end', () => process.exit(0))
}

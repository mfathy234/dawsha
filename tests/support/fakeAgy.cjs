const { appendFileSync, mkdirSync, writeFileSync } = require('node:fs')
const { join } = require('node:path')
const { randomUUID } = require('node:crypto')

// A stand-in for Antigravity's agy. It takes -r <id>, -c, -i <prompt> and --model, shows agy's footer, and when a line is
// submitted it writes history.jsonl and the conversation's transcript.jsonl under DAWSHA_AGY_HOME the way agy does.
const home = process.env.DAWSHA_AGY_HOME
const argv = process.argv.slice(2)
const flag = (...names) => {
  const at = argv.findIndex((arg) => names.includes(arg))
  return at >= 0 ? argv[at + 1] : undefined
}
const resumed = flag('-r', '--conversation')
const prompt = flag('-i', '--prompt-interactive')
const model = flag('--model') || 'gemini-4-hydrogen-high'
let id = resumed || process.env.FAKE_AGY_ID || ''
let step = 0
let typed = ''

if (process.env.FAKE_AGENT_LOG) {
  mkdirSync(process.env.FAKE_AGENT_LOG, { recursive: true })
  writeFileSync(join(process.env.FAKE_AGENT_LOG, 'agy.json'), JSON.stringify({ cwd: process.cwd(), args: argv }), 'utf8')
}

const stamp = () => new Date().toISOString()
const transcript = () => join(home, 'brain', id, '.system_generated', 'logs', 'transcript.jsonl')
const append = (file, record) => appendFileSync(file, JSON.stringify(record) + '\n')

function step_(type, source, extra) {
  const record = { step_index: step, source, type, status: 'DONE', created_at: stamp(), ...extra }
  step += 1
  return record
}

function submit(text) {
  if (!home || text.trim() === '') return
  if (!id) id = randomUUID()
  mkdirSync(join(home, 'brain', id, '.system_generated', 'logs'), { recursive: true })
  append(join(home, 'history.jsonl'), { display: text, timestamp: Date.now(), workspace: process.cwd(), conversationId: id })
  const file = transcript()
  append(file, step_('USER_INPUT', 'USER_EXPLICIT', { content: `<USER_REQUEST>\n${text}\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nThe current local time is now.\n</ADDITIONAL_METADATA>` }))
  setTimeout(() => append(file, step_('PLANNER_RESPONSE', 'MODEL', { model, content: `Echo: ${text}`, tool_calls: [{ name: 'run_command', args: { CommandLine: JSON.stringify('echo hi'), toolSummary: JSON.stringify('Say hi') } }] })), 200)
  setTimeout(() => append(file, step_('GENERIC', 'MODEL', { content: 'Created At: now\nCompleted At: now\nhi' })), 500)
  setTimeout(() => append(file, step_('PLANNER_RESPONSE', 'MODEL', { model, content: 'Done.' })), 800)
}

process.stdout.write(`READY agy${resumed ? ` resume ${resumed}` : ''}\r\n──────────\r\n> \r\n──────────\r\n? for shortcuts    auto · ${model}\r\n`)
if (prompt) submit(prompt)
if (process.stdin.isTTY) process.stdin.setRawMode(true)
process.stdin.on('data', (chunk) => {
  const text = chunk.toString('utf8').replace(/\u001b\[20[01]~/g, '')
  if (text === '\u001b') return
  typed += text.replace(/\r/g, '')
  if (text.includes('\r')) {
    process.stdout.write(`GOT ${JSON.stringify(typed)}\r\n`)
    submit(typed)
    typed = ''
  }
})
setInterval(() => undefined, 60_000)

import { describe, expect, it } from 'vitest'
import { createInventoryParser, parseInventory } from '../../src/shared/inventoryParse'

// Shapes copied from real Claude Code 2.1 and Codex logs, cut down to the fields the parser reads.
const lines = (...records: unknown[]): string => records.map((r) => JSON.stringify(r)).join('\n') + '\n'
const T = (second: number): string => new Date(Date.UTC(2026, 10, 30, 9, 0, second)).toISOString()
const MS = (second: number): number => Date.parse(T(second))

const use = (second: number, id: string, name: string, input: object, sidechain = false) => ({
  type: 'assistant',
  timestamp: T(second),
  ...(sidechain ? { isSidechain: true } : {}),
  message: { content: [{ type: 'tool_use', id, name, input }] }
})
const result = (second: number, id: string, extra: object = {}, isError = false) => ({
  type: 'user',
  timestamp: T(second),
  message: { content: [{ type: 'tool_result', tool_use_id: id, content: 'ok', ...(isError ? { is_error: true } : {}) }] },
  ...extra
})
const typed = (second: number, text: string) => ({ type: 'user', timestamp: T(second), message: { content: text } })

const claudeLog = lines(
  typed(0, '<command-name>/pdf</command-name>\n<command-args>report.pdf</command-args>'),
  use(1, 't1', 'TodoWrite', { todos: [{ content: 'Read the spec', activeForm: 'Reading the spec', status: 'in_progress' }, { content: 'Ship it', status: 'pending' }] }),
  use(2, 'm1', 'mcp__claude_ai_Gmail__search_threads', { query: 'from:boss', limit: 5 }),
  result(3, 'm1'),
  use(4, 'm2', 'mcp__claude_ai_Gmail__get_thread', { threadId: 'abc' }),
  result(5, 'm2', {}, true),
  use(6, 'g1', 'mcp__plugin_github_github__get_me', {}),
  use(7, 'r1', 'Read', { file_path: 'E:\\app\\src\\main.ts' }),
  use(8, 'r2', 'Read', { file_path: 'C:\\Users\\me\\.claude\\skills\\pdf\\SKILL.md' }),
  use(9, 'r3', 'Read', { file_path: 'C:\\Users\\me\\.claude\\projects\\E--app\\0f8c1f9a-1111-2222-3333-444455556666\\tool-results\\big.txt' }),
  use(10, 's1', 'Grep', { pattern: 'TODO', path: 'E:\\app\\src' }),
  use(11, 'e1', 'Edit', { file_path: 'E:\\app\\src\\main.ts', old_string: 'a', new_string: 'b\nc' }),
  use(12, 'w1', 'Write', { file_path: 'E:\\app\\src\\new.ts', content: 'one\ntwo\n' }),
  result(13, 'w1', { toolUseResult: { type: 'create' } }),
  use(14, 'w2', 'Write', { file_path: 'E:\\app\\README.md', content: 'x' }),
  result(15, 'w2', { toolUseResult: { type: 'update' } }),
  use(16, 'k1', 'Skill', { skill: 'frontend-design' }),
  use(17, 'h1', 'mcp__claude_ai_Gmail__list_labels', {}, true),
  use(18, 'h2', 'TodoWrite', { todos: [{ content: 'Helper step', status: 'pending' }] }, true),
  use(19, 'h3', 'Read', { file_path: 'E:\\app\\docs\\guide.md' }, true),
  use(20, 'p1', 'mcp__helper-desk__plan', { title: 'Build it', steps: [{ text: 'Step one', status: 'completed' }] })
)

describe('Claude inventory', () => {
  const inventory = parseInventory('claude', claudeLog)

  it('takes the to-do list from the last main-chat plan call, never a helper one', () => {
    expect(inventory.plan).toEqual({ title: 'Build it', steps: [{ text: 'Step one', status: 'completed' }], updatedAt: MS(20) })
  })

  it('groups MCP calls by connector, newest connector first, with failures and helper calls', () => {
    expect(inventory.connectors.map((c) => [c.name, c.count, c.failed])).toEqual([
      ['Gmail', 3, 1],
      ['GitHub', 1, 0]
    ])
    const gmail = inventory.connectors[0]
    expect(gmail.calls.map((c) => [c.tool, c.summary, c.failed, c.byHelper])).toEqual([
      ['search threads', 'from:boss', false, false],
      ['get thread', 'abc', true, false],
      ['list labels', '', false, true]
    ])
    expect(gmail.calls[0].at).toBe(MS(2))
  })

  it('does not count the plan tool as a connector', () => {
    expect(inventory.connectors.some((c) => c.key === 'helperdesk')).toBe(false)
  })

  it('lists files read, edited and created, without searches or Claude spill files', () => {
    const files = Object.fromEntries(inventory.files.map((f) => [f.path, f]))
    expect(Object.keys(files).sort()).toEqual(['E:\\app\\README.md', 'E:\\app\\docs\\guide.md', 'E:\\app\\src\\main.ts', 'E:\\app\\src\\new.ts'])
    expect(files['E:\\app\\src\\main.ts']).toMatchObject({ reads: 1, edits: 1, created: false, added: 2, removed: 1 })
    expect(files['E:\\app\\src\\new.ts']).toMatchObject({ reads: 0, edits: 1, created: true, added: 2 })
    expect(files['E:\\app\\README.md'].created).toBe(false)
    expect(files['E:\\app\\docs\\guide.md'].byHelper).toBe(true)
  })

  it('counts skills from the Skill tool and a SKILL.md read, and a typed command that ran no skill not at all', () => {
    expect(inventory.skills.map((s) => [s.name, s.uses, s.via, s.path ?? ''])).toEqual([
      ['frontend-design', 1, 'tool', ''],
      ['pdf', 1, 'read', 'C:\\Users\\me\\.claude\\skills\\pdf\\SKILL.md']
    ])
  })

  it('takes a skill folder from the line Claude Code logs when a skill runs', () => {
    const meta = (second: number, folder: string, source?: string) => ({
      type: 'user',
      isMeta: true,
      timestamp: T(second),
      ...(source ? { sourceToolUseID: source } : {}),
      message: { content: [{ type: 'text', text: `Base directory for this skill: ${folder}\n\n# The skill` }] }
    })
    const skills = parseInventory('claude', lines(
      typed(0, '<command-name>/model</command-name>'),
      { type: 'assistant', timestamp: T(1), message: { content: [{ type: 'text', text: 'Set model.' }] } },
      typed(2, '<command-name>/document-skills:pdf</command-name>'),
      meta(3, 'C:\\skills\\pdf'),
      use(4, 'k1', 'Skill', { skill: 'run' }),
      meta(5, '/home/me/skills/run/', 'k1')
    )).skills
    expect(skills).toEqual([
      { name: 'run', uses: 1, lastAt: MS(4), via: 'tool', path: '/home/me/skills/run/SKILL.md' },
      { name: 'document-skills:pdf', uses: 1, lastAt: MS(2), via: 'command', path: 'C:\\skills\\pdf\\SKILL.md' }
    ])
  })

  it('gives the same inventory when the log arrives in pieces', () => {
    const parser = createInventoryParser('claude')
    const all = claudeLog.split('\n')
    const cut = Math.floor(all.length / 2)
    parser.feed(all.slice(0, cut).join('\n') + '\n')
    parser.feed(all.slice(cut).join('\n'))
    expect(parser.snapshot()).toEqual(inventory)
  })

  it('does not count a repeated call twice', () => {
    const twice = parseInventory('claude', lines(use(1, 'm1', 'mcp__github__get_me', {}), use(1, 'm1', 'mcp__github__get_me', {})))
    expect(twice.connectors[0].count).toBe(1)
  })

  it('keeps task ids apart after a delete, so later updates land on the right step', () => {
    const created = (second: number, call: string, subject: string, id: string) => [
      use(second, call, 'TaskCreate', { subject }),
      result(second, call, { toolUseResult: { task: { id } } })
    ]
    const tasks = parseInventory('claude', lines(
      ...created(1, 'c1', 'One', '1'),
      ...created(2, 'c2', 'Two', '2'),
      ...created(3, 'c3', 'Three', '3'),
      use(4, 'd2', 'TaskUpdate', { taskId: '2', status: 'deleted' }),
      ...created(5, 'c4', 'Four', '4'),
      ...created(6, 'c5', 'Five', '5'),
      use(7, 'u3', 'TaskUpdate', { taskId: '3', status: 'completed' }),
      use(8, 'u5', 'TaskUpdate', { taskId: '5', status: 'in_progress' })
    ))
    expect(tasks.plan.steps.map((step) => [step.id, step.text, step.status])).toEqual([
      ['1', 'One', 'pending'],
      ['3', 'Three', 'completed'],
      ['4', 'Four', 'pending'],
      ['5', 'Five', 'in_progress']
    ])
  })

  it('gives parallel TaskCreate calls their own ids when the results come after all the calls', () => {
    const tasks = parseInventory('claude', lines(
      use(1, 'c1', 'TaskCreate', { subject: 'A' }),
      use(1, 'c2', 'TaskCreate', { subject: 'B' }),
      result(2, 'c1', { toolUseResult: { task: { id: '7' } } }),
      result(2, 'c2', { toolUseResult: { task: { id: '8' } } }),
      use(3, 'u8', 'TaskUpdate', { taskId: '8', status: 'completed' })
    ))
    expect(tasks.plan.steps.map((step) => [step.id, step.status])).toEqual([['7', 'pending'], ['8', 'completed']])
  })

  it('gives a TaskCreate step the id from its result', () => {
    const tasks = parseInventory('claude', lines(
      use(1, 'c1', 'TaskCreate', { subject: 'Write docs' }),
      result(2, 'c1', { toolUseResult: { task: { id: '42' } } }),
      use(3, 'u1', 'TaskUpdate', { taskId: '42', status: 'completed' })
    ))
    expect(tasks.plan.steps).toEqual([{ text: 'Write docs', status: 'completed', id: '42' }])
  })
})

const codexItem = (second: number, item: object) => ({ type: 'event_msg', timestamp: T(second), payload: { type: 'item_completed', item } })
const codexCall = (second: number, callId: string, name: string, args: object) => ({
  type: 'response_item',
  timestamp: T(second),
  payload: { type: 'function_call', call_id: callId, name, arguments: JSON.stringify(args) }
})

describe('Codex inventory', () => {
  it('reads MCP calls, file changes and update_plan from a log with finished items', () => {
    const inventory = parseInventory('codex', lines(
      codexCall(1, 'p1', 'update_plan', { explanation: 'Fix it', plan: [{ step: 'Find the bug', status: 'in_progress' }] }),
      codexCall(2, 'x1', 'apply_patch', { input: '*** Begin Patch\n*** Add File: src/b.ts\n+one\n*** End Patch' }),
      codexItem(3, { type: 'McpToolCall', id: 'm1', server: 'linear', tool: 'list_issues', arguments: { query: 'bug' }, status: 'completed', result: { content: [] } }),
      codexItem(4, { type: 'McpToolCall', id: 'm2', server: 'linear', tool: 'get_issue', arguments: { id: 'L-1' }, status: 'failed' }),
      codexItem(5, { type: 'FileChange', id: 'f1', status: 'completed', changes: { 'src/a.ts': { type: 'update', unified_diff: '@@\n-old\n+new\n+more' }, 'src/b.ts': { type: 'add', content: 'one' }, 'src/c.ts': { type: 'delete' } } })
    ))
    expect(inventory.plan.steps).toEqual([{ text: 'Find the bug', status: 'in_progress' }])
    expect(inventory.plan.title).toBe('Fix it')
    expect(inventory.connectors.map((c) => [c.name, c.count, c.failed])).toEqual([['Linear', 2, 1]])
    expect(inventory.connectors[0].calls[0].summary).toBe('bug')
    expect(inventory.files.map((f) => [f.path, f.edits, f.created, f.added, f.removed])).toEqual([
      ['src/a.ts', 1, false, 2, 1],
      ['src/b.ts', 1, true, 1, 0]
    ])
  })

  it('reads apply_patch from an older log without finished items', () => {
    const inventory = parseInventory('codex', lines(
      codexCall(1, 'x1', 'apply_patch', { input: '*** Begin Patch\n*** Add File: src/b.ts\n+one\n*** Update File: src/a.ts\n-a\n+b\n*** End Patch' })
    ))
    expect(inventory.files.map((f) => [f.path, f.created])).toEqual([
      ['src/b.ts', true],
      ['src/a.ts', false]
    ])
  })
})

describe('shell commands', () => {
  const withCwd = (record: Record<string, unknown>, cwd = 'E:\\app') => ({ ...record, cwd })

  it('counts every command with its description and failure, newest first', () => {
    const inventory = parseInventory('claude', lines(
      withCwd(use(1, 'b1', 'Bash', { command: 'npm test', description: 'Run the tests' })),
      withCwd(result(2, 'b1', {}, true)),
      withCwd(use(3, 'p1', 'PowerShell', { command: 'Start-Sleep -Seconds 4' }))
    ))
    expect(inventory.commands.count).toBe(2)
    expect(inventory.commands.failed).toBe(1)
    expect(inventory.commands.recent.map((run) => [run.id, run.text, run.description, run.failed])).toEqual([
      ['p1', 'Start-Sleep -Seconds 4', '', false],
      ['b1', 'npm test', 'Run the tests', true]
    ])
  })

  it('adds the files a command reads or writes, resolved against the log cwd, as the same file the tools name', () => {
    const inventory = parseInventory('claude', lines(
      withCwd(use(1, 'r1', 'Read', { file_path: 'E:\\app\\src\\a.ts' })),
      withCwd(use(2, 'b1', 'Bash', { command: "sed -n '1,40p' src/a.ts && sed -i 's/x/y/' /e/app/src/b.ts" })),
      withCwd(use(3, 'p1', 'PowerShell', { command: 'Get-Content README.md -TotalCount 5' }))
    ))
    const files = Object.fromEntries(inventory.files.map((file) => [file.path.replace(/\\/g, '/'), file]))
    expect(Object.keys(files).sort()).toEqual(['E:/app/README.md', 'E:/app/src/a.ts', 'E:/app/src/b.ts'])
    expect(files['E:/app/src/a.ts']).toMatchObject({ reads: 2, viaShell: false })
    expect(files['E:/app/src/b.ts']).toMatchObject({ edits: 1, reads: 0, viaShell: true })
    expect(files['E:/app/README.md']).toMatchObject({ reads: 1, viaShell: true })
  })

  it('lists web fetches and searches under one Web connector', () => {
    const inventory = parseInventory('claude', lines(
      use(1, 'w1', 'WebFetch', { url: 'https://example.com/docs', prompt: 'summarise' }),
      use(2, 'w2', 'WebSearch', { query: 'electron safeStorage' }),
      result(3, 'w2', {}, true)
    ))
    expect(inventory.connectors.map((entry) => [entry.name, entry.count, entry.failed])).toEqual([['Web', 2, 1]])
    expect(inventory.connectors[0].calls.map((call) => [call.tool, call.summary])).toEqual([['fetch', 'https://example.com/docs'], ['search', 'electron safeStorage']])
  })

  it("keeps the agent's scratchpad files but leaves out Claude Code's background-task output", () => {
    const inventory = parseInventory('claude', lines(withCwd(use(1, 'b1', 'Bash', {
      command: 'tail -5 /c/Users/me/AppData/Local/Temp/claude/0666d9c7/e64b5e5d-6bad-4a46-85c2-25fa428b54e5/scratchpad/build.log && cat /c/Users/me/AppData/Local/Temp/claude/0666d9c7/e64b5e5d-6bad-4a46-85c2-25fa428b54e5/tasks/b4ik.output'
    }))))
    expect(inventory.files.map((file) => file.path)).toEqual(['C:/Users/me/AppData/Local/Temp/claude/0666d9c7/e64b5e5d-6bad-4a46-85c2-25fa428b54e5/scratchpad/build.log'])
    expect(inventory.commands.count).toBe(1)
  })

  it('counts a SKILL.md read through the shell as a skill, not a file', () => {
    const inventory = parseInventory('claude', lines(withCwd(use(1, 'b1', 'Bash', { command: 'cat /c/Users/me/.claude/skills/pdf/SKILL.md' }))))
    expect(inventory.files).toEqual([])
    expect(inventory.skills.map((skill) => [skill.name, skill.via])).toEqual([['pdf', 'read']])
  })

  it('reads Codex commands from finished items, with their exit code and folder', () => {
    const inventory = parseInventory('codex', lines(
      codexItem(1, { type: 'CommandExecution', id: 'c1', command: ['bash', '-lc', 'cat src/a.ts'], cwd: '/home/me/app', exit_code: 0, status: 'completed' }),
      codexItem(2, { type: 'CommandExecution', id: 'c2', command: ['bash', '-lc', 'npm test'], cwd: '/home/me/app', exit_code: 1, status: 'completed' })
    ))
    expect(inventory.commands).toMatchObject({ count: 2, failed: 1 })
    expect(inventory.commands.recent.map((run) => run.text)).toEqual(['npm test', 'cat src/a.ts'])
    expect(inventory.files.map((file) => [file.path, file.reads, file.viaShell])).toEqual([['/home/me/app/src/a.ts', 1, true]])
  })
})

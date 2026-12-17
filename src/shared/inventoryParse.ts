/**
 * Reads a Claude or Codex session log into a ChatInventory. Logs only grow, so the parser is fed whole lines
 * in pieces and keeps its state between them: a tool result can arrive in a later piece than its call.
 */
import { mcpParts, toolKind } from './chatKind'
import {
  EMPTY_COMMANDS,
  EMPTY_PLAN,
  INVENTORY_COMMAND_MAX,
  INVENTORY_MAX_COMMITS,
  INVENTORY_MAX_FILES,
  INVENTORY_MAX_FOLDERS,
  INVENTORY_MAX_RUNS,
  type ArtifactEntry,
  type ChatInventory,
  type CommandSummary,
  type CommandWindow,
  type ConnectorEntry,
  type FailedServer,
  type FileTouch,
  type HelperNote,
  type InventoryAgent,
  type InventoryPlan,
  type PullEntry,
  type SessionCommit,
  type SkillUse,
  type SkillVia
} from './chatInventory'
import { connectorKey, humanTool } from './connectorName'
import { addCommand, addConnectorCall, applyPlanCall, callSummary, failCommand, failConnectorCall, failedServersOf, isMcpPlanTool, nextTaskId, stillFailed, touchFile, useSkill, type Touch } from './inventoryReduce'
import { artifactCall, deleteArtifact, deletedUrl, failArtifact, isArtifactServer, mcpArtifactCall, mcpPublished, publishArtifact, publishedTitle, publishedUrl, type ArtifactCall, type PublishedPage } from './inventoryArtifacts'
import { parseTaskNotifications, resultNote } from './inventoryHelpers'
import { INVENTORY_MAX_PULLS, outputPullRefs, pullBatchText, pullCommand, pullConnectorCall, pullObservations, pullOutputFailed, pullOutputSession, pullText, ShellVariables, touchPull, type PullCall, type PullRef, type PullResolution } from './inventoryPulls'
import { shellSegments, shellTouches, type ShellDialect } from './shellTouches'
import { classifyTool, parsePatch, patchBody } from './timelineParse'
import { agyToolCalls, agyUserText, type AgyToolCall } from './agySession'
import { asTime, blockText, codexTool, flat, isRecord, parseJson, records, type Json } from './transcript'

export interface InventoryParser {
  /** Adds whole lines of log text. */
  feed(text: string): void
  snapshot(): ChatInventory
}

const PLAN_TOOLS: ReadonlySet<string> = new Set(['todowrite', 'taskcreate', 'taskupdate', 'update_plan'])
const CREATE_TOOLS: ReadonlySet<string> = new Set(['write', 'create_file', 'write_file'])
/** Reads that list or search rather than open a file; they are not files the session read. */
const SEARCH_TOOLS: ReadonlySet<string> = new Set(['glob', 'grep', 'ls', 'list_directory', 'search_file_content', 'grep_search'])
const SKILL_FILE = /([^\\/]+)[\\/]SKILL\.md$/i
/**
 * Claude Code's own files: copies of big tool results, its session folders, and the background-task output it
 * keeps under the temp folder. Not files anyone gave the session. Its scratchpad stays: the agent writes files there on purpose.
 */
const SPILL = [
  /[\\/]tool-results[\\/]/i,
  /[\\/]\.claude[\\/]projects[\\/][^\\/]+[\\/][0-9a-f-]{36}[\\/]/i,
  /[\\/][0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}[\\/]tasks[\\/]/i
]
const WEB_TOOLS: Readonly<Record<string, string>> = { webfetch: 'fetch', web_fetch: 'fetch', websearch: 'search', web_search: 'search', google_web_search: 'search' }
const COMMAND_NAME = /<command-name>\s*\/?([^<\s]+)\s*<\/command-name>/
/** The line Claude Code adds when a skill runs, whether the Skill tool or a typed slash command started it. */
const SKILL_DIR = /Base directory for this skill:\s*([^\r\n]+)/
const ADDED_FILE = /^\*\*\* Add File:\s*(.+)$/gm

const str = (value: unknown): string => (typeof value === 'string' ? value : '')
/** One key per file however it was spelled: forward slashes, and an upper-case Windows drive letter. */
const fileKey = (path: string): string => path.replace(/\\/g, '/').replace(/^([a-z]):/, (_match, drive: string) => `${drive.toUpperCase()}:`)
const WRAPPER = /^(?:bash|sh|zsh|pwsh|powershell|cmd)(?:\.exe)?$/i
const POWERSHELL = /^(?:pwsh|powershell)(?:\.exe)?$/i

/** The command a shell tool ran, without a `bash -lc` or `powershell -Command` wrapper. */
function shellCommand(input: Json): { text: string; dialect: ShellDialect } {
  const command = input.command ?? input.cmd
  if (Array.isArray(command)) {
    const parts = command.map(String)
    const program = parts[0]?.split(/[\\/]/).pop() ?? ''
    const wrapped = parts.length >= 3 && WRAPPER.test(program) && parts[1].startsWith('-')
    return { text: wrapped ? parts[parts.length - 1] : parts.join(' '), dialect: POWERSHELL.test(program) ? 'powershell' : 'bash' }
  }
  return { text: str(command), dialect: 'bash' }
}

/** Map keeps insertion order; moving a key to the end keeps "most recently used" last. */
function bump<V>(map: Map<string, V>, key: string, value: V): void {
  map.delete(key)
  map.set(key, value)
}

interface Call {
  id: string
  name: string
  input: Json
  at: number
  byHelper: boolean
}

class InventoryBuilder {
  private plan: InventoryPlan = EMPTY_PLAN
  private readonly connectors = new Map<string, ConnectorEntry>()
  private readonly files = new Map<string, FileTouch>()
  private readonly skills = new Map<string, SkillUse>()
  private failedServers: FailedServer[] = []
  private readonly helperNotes = new Map<string, HelperNote>()
  private readonly artifacts = new Map<string, ArtifactEntry>()
  /** Artifact tool and connector calls waiting for their result, which names the page's link. */
  private readonly pendingArtifacts = new Map<string, { call: ArtifactCall; viaConnector: boolean }>()
  /** The link of each page the connector named by slug, so a later update or delete finds its row. */
  private readonly slugUrls = new Map<string, string>()
  private readonly pulls = new Map<string, PullEntry>()
  /** Commands and connector calls about pull requests, waiting for the output that names them. */
  private readonly pendingPulls = new Map<string, PullCall>()
  private unresolvedPulls: PullResolution[] = []
  private readonly pullSessions = new Map<string, string>()
  private readonly pullPolls = new Map<string, string>()
  private readonly pendingPullText = new Map<string, string>()
  /** Connector key of each MCP call, so a failed result can be marked on it. */
  private readonly callConnector = new Map<string, string>()
  /** TaskCreate calls waiting for the id their result gives, to the provisional id they got. */
  private readonly pendingTasks = new Map<string, string>()
  /** Write calls waiting for their result, which says whether the file was new. */
  private readonly pendingWrites = new Map<string, string>()
  /** Skill tool calls by id, so the run that follows can give the skill its folder. */
  private readonly skillCalls = new Map<string, string>()
  /** A typed slash command, counted as a skill only if the next record shows a skill ran. */
  private typed: { name: string; at: number } | null = null
  /** Call ids already counted, so a log that repeats a call does not count it twice. */
  private readonly seen = new Set<string>()
  private commands: CommandSummary = EMPTY_COMMANDS
  /** The folder the session's commands run in, from the log; relative paths in commands resolve against it. */
  private cwd = ''
  /** When and where the session worked, for checking its changes against git. */
  private startedAt = 0
  private previousAt = 0
  private latestAt = 0
  /** Commits by the call that made them, oldest first; the call id lets its result add the sha or drop a failed one. */
  private readonly commits: { call: string; commit: SessionCommit }[] = []
  /** When each shell command ran, by call id, oldest first; open (to 0) until its result. */
  private readonly runs = new Map<string, CommandWindow & { cwd: string }>()
  /** Background commands by task id: their window stays open until the task's notification. */
  private readonly background = new Map<string, string>()
  private readonly folders: string[] = []

  setCwd(cwd: string): void {
    if (cwd.trim() !== '') this.cwd = cwd.trim()
  }

  /** The earliest time the readable part of the log names, and the two latest, for when a command began. */
  noteTime(at: number): void {
    if (at > 0 && (this.startedAt === 0 || at < this.startedAt)) this.startedAt = at
    if (at > this.latestAt) {
      this.previousAt = this.latestAt
      this.latestAt = at
    }
  }

  /** The log's last time before `at`: a Codex item that says nothing of how long it took began after it. */
  lastAt(at: number): number {
    if (this.latestAt > 0 && this.latestAt < at) return this.latestAt
    return this.previousAt > 0 && this.previousAt < at ? this.previousAt : at
  }

  private noteFolder(folder: string): void {
    if (folder === '') return
    const at = this.folders.indexOf(folder)
    if (at >= 0) this.folders.splice(at, 1)
    this.folders.push(folder)
    if (this.folders.length > INVENTORY_MAX_FOLDERS) this.folders.shift()
  }

  call(call: Call): void {
    if (call.id !== '') {
      if (this.seen.has(call.id)) return
      this.seen.add(call.id)
    }
    const lower = call.name.toLowerCase()
    const original = lower === 'write_stdin' ? this.pullSessions.get(String(call.input.session_id)) : undefined
    if (original) this.pullPolls.set(call.id, original)
    this.pullsMentioned(pullText(call.input), call.at)
    if (PLAN_TOOLS.has(lower) || isMcpPlanTool(call.name, call.input)) {
      if (!call.byHelper) this.planCall(call, lower)
      return
    }
    if (call.name === 'Artifact') {
      const artifact = artifactCall(call.input, call.at)
      if (artifact && call.id !== '') this.pendingArtifacts.set(call.id, { call: artifact, viaConnector: false })
      return
    }
    const mcp = mcpParts(call.name)
    if (mcp) {
      // A page published through the artifact connector lists under Artifacts too; the call still counts as a connector call.
      const artifact = isArtifactServer(mcp.server) ? mcpArtifactCall(mcp.tool, call.input, call.at) : null
      if (artifact && call.id !== '') this.pendingArtifacts.set(call.id, { call: artifact, viaConnector: true })
      return this.connector(call.id, mcp.server, mcp.tool, call.input, call.at, call.byHelper, false)
    }
    // The agent's own web tools reach outside the machine like a connector does, so they list as one: Web.
    const web = WEB_TOOLS[lower]
    if (web) return this.connector(call.id, 'web', web, call.input, call.at, call.byHelper, false)
    if (lower === 'skill') {
      const name = (str(call.input.skill) || str(call.input.command)).trim().replace(/^\//, '')
      if (name !== '') {
        this.skill(name, 'tool', call.at)
        if (call.id !== '') this.skillCalls.set(call.id, name)
      }
      return
    }
    if (toolKind(call.name) === 'shell') {
      const shell = shellCommand(call.input)
      // PowerShell's own tool passes a plain string; it is still PowerShell.
      const dialect: ShellDialect = lower === 'powershell' ? 'powershell' : shell.dialect
      this.commandRun(call.id, shell.text, str(call.input.description), dialect, call.at, call.byHelper, false)
      this.shellPull(call.id, shell.text, call.at, undefined, str(call.input.workdir ?? call.input.cwd) || this.cwd, dialect)
    }
    this.fileCall(call, lower)
  }

  /** A shell command: counted in Commands, and the files it certainly read or wrote go to Files, marked as via shell. */
  commandRun(id: string, text: string, description: string, dialect: ShellDialect, at: number, byHelper: boolean, failed: boolean, ran?: CommandWindow): void {
    if (text.trim() === '') return
    this.commands = addCommand(this.commands, { id, text: flat(text, INVENTORY_COMMAND_MAX), description: flat(description, 120), at, failed, byHelper })
    // Where each part of the line ran, and which parts were commits: the main process asks git about those folders.
    let cwd = this.cwd
    for (const segment of shellSegments(text, dialect, this.cwd)) {
      this.noteFolder(segment.cwd)
      cwd = segment.cwd || cwd
      const words = segment.words.map((word) => word.toLowerCase())
      if (!failed && words[0] === 'git' && words.includes('commit')) this.addCommit(id, { at, cwd: segment.cwd, sha: '' })
    }
    // A Claude command runs from its call until its result; a Codex item is logged once it ended.
    const key = id || `~${this.runs.size}:${at}`
    this.runs.delete(key)
    this.runs.set(key, { ...(ran ?? { from: at, to: 0 }), cwd })
    while (this.runs.size > INVENTORY_MAX_RUNS) {
      const oldest = this.runs.keys().next().value
      if (oldest === undefined) break
      this.runs.delete(oldest)
    }
    for (const touch of shellTouches(text, dialect, this.cwd)) {
      const skill = touch.kind === 'read' ? SKILL_FILE.exec(touch.path) : null
      if (skill) this.skill(skill[1], 'read', at, touch.path)
      else this.touch({ path: touch.path, kind: touch.kind, at, byHelper, viaShell: true })
    }
  }

  private addCommit(call: string, commit: SessionCommit): void {
    this.commits.push({ call, commit })
    if (this.commits.length > INVENTORY_MAX_COMMITS) this.commits.shift()
  }

  /**
   * A shell command's result: its window closes, unless the command went to the background, whose window closes
   * on the task's notification. Claude Code records the commit a call made: its sha names the commit's files
   * exactly. A `git commit` that failed with no commit recorded made none.
   */
  private commandEnded(id: string, failed: boolean, value: unknown, at: number): void {
    const run = this.runs.get(id)
    if (!run) return
    const task = isRecord(value) ? str(value.backgroundTaskId) : ''
    if (task !== '') this.background.set(task, id)
    else if (run.to === 0) run.to = Math.max(at, run.from)
    const operation = isRecord(value) && isRecord(value.gitOperation) ? value.gitOperation : {}
    const sha = isRecord(operation.commit) ? str(operation.commit.sha).trim() : ''
    const mine = this.commits.filter((entry) => entry.call === id)
    if (/^[0-9a-f]{4,64}$/i.test(sha)) {
      if (mine.length === 0) this.addCommit(id, { at: run.from, cwd: run.cwd, sha })
      for (const entry of mine) entry.commit = { ...entry.commit, sha }
    } else if (failed) {
      for (const entry of mine) this.commits.splice(this.commits.indexOf(entry), 1)
    }
  }

  /** Background tasks that ended: the windows of the commands that started them close. */
  tasksEnded(ids: readonly string[], at: number): void {
    for (const task of ids) {
      const run = this.runs.get(this.background.get(task) ?? '')
      if (run && run.to === 0) run.to = Math.max(at, run.from)
      this.background.delete(task)
    }
  }

  /** A call to an MCP server, from a Claude tool name or a Codex McpToolCall item. */
  connector(id: string, server: string, tool: string, input: unknown, at: number, byHelper: boolean, failed: boolean): void {
    this.notePullCall(id, pullConnectorCall(tool, input, at, server))
    const key = connectorKey(server)
    const entry = addConnectorCall(this.connectors.get(key), server, { id, tool: humanTool(tool, server), summary: callSummary(input), at, failed, byHelper })
    bump(this.connectors, key, entry)
    if (id !== '') this.callConnector.set(id, key)
  }

  /** A tool result: marks a failed connector call, a file Write made new, and gives a TaskCreate step its real id. */
  result(id: string, failed: boolean, value: unknown, text = '', at = 0): void {
    if (this.pullContinuation(id, failed, value, text, at)) return
    this.commandEnded(id, failed, value, at)
    const ended = resultNote(value)
    if (ended) this.helperEnded([ended])
    const artifact = this.pendingArtifacts.get(id)
    if (artifact) {
      this.pendingArtifacts.delete(id)
      this.artifactResult(artifact.call, artifact.viaConnector, failed, value, text)
    }
    const pull = this.pendingPulls.get(id)
    if (pull) {
      this.pendingPulls.delete(id)
      this.pullResult(pull, failed, (this.pendingPullText.get(id) || '') + '\n' + text + '\n' + pullText(value))
      this.pendingPullText.delete(id)
    } else this.pullsMentioned(text + '\n' + pullText(value), at)
    const key = this.callConnector.get(id)
    const entry = key === undefined ? undefined : this.connectors.get(key)
    if (failed && key !== undefined && entry) this.connectors.set(key, failConnectorCall(entry, id))
    if (failed) this.commands = failCommand(this.commands, id)
    const written = this.pendingWrites.get(id)
    if (written !== undefined) {
      this.pendingWrites.delete(id)
      const file = this.files.get(fileKey(written))
      if (file && !failed && isRecord(value) && value.type === 'create') this.files.set(fileKey(written), { ...file, created: true })
    }
    const provisional = this.pendingTasks.get(id)
    if (provisional === undefined) return
    this.pendingTasks.delete(id)
    const real = isRecord(value) && isRecord(value.task) ? str(value.task.id) || (typeof value.task.id === 'number' ? String(value.task.id) : '') : ''
    const taskId = real || nextTaskId(this.plan)
    this.plan = { ...this.plan, steps: this.plan.steps.map((step) => (step.id === provisional ? { ...step, id: taskId } : step)) }
  }

  private pullContinuation(id: string, failed: boolean, value: unknown, text: string, at: number): boolean {
    const original = this.pullPolls.get(id)
    if (original) {
      this.pullPolls.delete(id)
      this.result(original, failed, value, text, at)
      return true
    }
    const session = pullOutputSession(value) || pullOutputSession(text)
    if (session && this.pendingPulls.has(id)) {
      this.pullSessions.set(session, id)
      const output = text + '\n' + pullText(value)
      this.pendingPullText.set(id, ((this.pendingPullText.get(id) || '') + '\n' + output).slice(0, 128_000))
      this.pullsMentioned(output, at)
      return true
    }
    for (const [sessionId, callId] of this.pullSessions) if (callId === id) this.pullSessions.delete(sessionId)
    return false
  }

  /** A notification or a foreground result saying how a helper ended; the newest note of a helper stands. */
  helperEnded(notes: readonly HelperNote[]): void {
    for (const note of notes) this.helperNotes.set(note.id, note)
  }

  /** Claude Code's own list of servers that failed to connect, as of this moment in the log. */
  serversFailed(raw: unknown, at: number): void {
    this.failedServers = failedServersOf(raw, at)
  }

  private artifactResult(call: ArtifactCall, viaConnector: boolean, failed: boolean, value: unknown, text: string): void {
    const known = call.url || (call.slug === '' ? '' : (this.slugUrls.get(call.slug) ?? ''))
    const keyOf = (url: string): string => url || (call.slug !== '' ? `slug:${call.slug}` : call.kind === 'publish' && call.file !== '' ? `file:${fileKey(call.file)}` : '')
    if (call.kind === 'delete') {
      const key = keyOf(known)
      const entry = this.artifacts.get(key)
      if (!failed && entry) bump(this.artifacts, key, deleteArtifact(entry))
      return
    }
    if (failed) {
      const gone = deletedUrl(text)
      const goneEntry = gone === '' ? undefined : this.artifacts.get(gone)
      if (goneEntry) bump(this.artifacts, gone, deleteArtifact(goneEntry))
      const key = keyOf(known)
      if (gone === '' && key !== '') bump(this.artifacts, key, failArtifact(this.artifacts.get(key), key, known, call))
      return
    }
    const page: PublishedPage = viaConnector ? mcpPublished(value, text) : { url: publishedUrl(value, text, call.url), slug: '', title: publishedTitle(value) }
    const url = page.url || known
    for (const slug of [page.slug, call.slug]) if (slug !== '' && url !== '') this.slugUrls.set(slug, url)
    const key = keyOf(url)
    if (key === '') return
    // A page first listed by its slug, after a failed publish, moves to its link once a result names one.
    const slugKey = page.slug || call.slug
    const early = url !== '' && slugKey !== '' ? this.artifacts.get(`slug:${slugKey}`) : undefined
    if (early) this.artifacts.delete(`slug:${slugKey}`)
    bump(this.artifacts, key, publishArtifact(this.artifacts.get(key) ?? (early && { ...early, key }), key, url, call, page.title))
  }

  /** A call that may concern pull requests; one without an id (some Codex items) is settled at once. */
  notePullCall(id: string, pull: PullCall | null, output?: { failed: boolean; text: string }): void {
    if (!pull) return
    pull = { ...pull, cwd: pull.cwd ?? this.cwd }
    if (output || id === '') this.pullResult(pull, output?.failed ?? false, output?.text ?? '')
    else this.pendingPulls.set(id, pull)
  }

  shellPull(id: string, text: string, at: number, output?: { failed: boolean; text: string }, cwd = this.cwd, dialect: ShellDialect = 'bash'): void {
    const vars = new ShellVariables()
    const calls: PullCall[] = []
    for (const segment of shellSegments(text, dialect, cwd)) {
      if (dialect === 'bash') vars.step(segment.words)
      if (!/^(?:gh pr|az repos pr)\b/.test(segment.words.join(' '))) continue
      const command = segment.words.map(word => vars.expand(word)).map(word => /[\s"']/.test(word) ? JSON.stringify(word) : word).join(' ')
      const call = pullCommand(command, at)
      if (call) calls.push({ ...call, cwd: segment.cwd || cwd })
    }
    if (calls.length === 0) {
      if (output) this.pullsMentioned(output.text, at)
      return
    }
    this.notePullCall(id, calls.length === 1 ? calls[0] : { ...calls[0], batch: calls }, output)
  }

  /** Pull requests a person pasted into a prompt: the session was asked to work on them. */
  pullsMentioned(text: string, at: number): void {
    for (const ref of outputPullRefs(text)) this.pull(ref, 'seen', '', at, false)
  }

  private pullResult(call: PullCall, failed: boolean, text: string, strict = false): void {
    if (call.batch) {
      const cwds = new Set(call.batch.map(one => one.cwd ?? call.cwd))
      const shared = cwds.size > 1 || call.batch.some(one => !one.base)
      call.batch.forEach((one, index, all) => this.pullResult({ ...one, cwd: one.cwd ?? call.cwd }, failed, pullBatchText(text, index, all.length), shared))
      return
    }
    const steps = pullObservations(call, text, [...this.pulls.values()], strict)
    for (const step of steps) this.pull(step.ref, step.action, step.title, call.at, failed)
    if (call.host && !steps.some(step => step.target)) {
      this.unresolvedPulls.push({ call, text, failed, cwd: call.cwd ?? this.cwd, ...(strict ? { strict } : {}) })
      if (this.unresolvedPulls.length > 500) this.unresolvedPulls.shift()
    }
  }

  private pull(ref: PullRef, action: PullCall['action'], title: string, at: number, failed: boolean): void {
    const key = ref.url.toLowerCase()
    const old = this.pulls.get(key)
    if (!old && this.pulls.size >= INVENTORY_MAX_PULLS) return
    bump(this.pulls, key, touchPull(old, ref, action, title, at, failed))
  }

  skill(name: string, via: SkillVia, at: number, path?: string): void {
    bump(this.skills, name, useSkill(this.skills.get(name), name, via, at, path))
  }

  /** A slash command the person typed. Most are built in (/model, /plugin); a skill is known once it runs. */
  typedCommand(name: string, at: number): void {
    this.typed = { name, at }
  }

  /** The agent answered: a typed command that ran no skill was not one. */
  replied(): void {
    this.typed = null
  }

  /** A skill ran from this folder: it names the skill's SKILL.md and confirms a typed command was a skill. */
  skillRan(folder: string, sourceCallId: string, at: number): void {
    const dir = folder.trim().replace(/[\\/]+$/, '')
    const path = `${dir}${dir.includes('\\') ? '\\' : '/'}SKILL.md`
    const called = this.skillCalls.get(sourceCallId)
    if (called !== undefined) {
      const entry = this.skills.get(called)
      if (entry) this.skills.set(called, { ...entry, path })
      return
    }
    const typed = this.typed
    this.typed = null
    this.skill(typed?.name ?? dir.split(/[\\/]/).pop() ?? dir, 'command', typed?.at ?? at, path)
  }

  touch(touch: Touch): void {
    if (SPILL.some((pattern) => pattern.test(touch.path))) return
    const key = fileKey(touch.path)
    const old = this.files.get(key)
    if (!old && this.files.size >= INVENTORY_MAX_FILES) return
    bump(this.files, key, touchFile(old, touch))
  }

  snapshot(): ChatInventory {
    this.unresolvedPulls = this.unresolvedPulls.filter(item => {
      const steps = pullObservations(item.call, item.text, [...this.pulls.values()], item.strict)
      for (const step of steps) if (step.target) this.pull(step.ref, step.action, step.title, item.call.at, item.failed)
      return !steps.some(step => step.target)
    })
    return {
      plan: this.plan,
      connectors: [...this.connectors.values()].reverse(),
      files: [...this.files.values()],
      skills: [...this.skills.values()].reverse(),
      failedServers: stillFailed(this.failedServers, [...this.connectors.values()]),
      artifacts: [...this.artifacts.values()].reverse(),
      pulls: [...this.pulls.values()].reverse().sort((a, b) => b.lastAt - a.lastAt),
      ...(this.unresolvedPulls.length ? { unresolvedPulls: [...this.unresolvedPulls] } : {}),
      helperNotes: [...this.helperNotes.values()],
      helpers: [],
      commands: this.commands,
      activity: { startedAt: this.startedAt, commits: this.commits.map((entry) => entry.commit), runs: mergeRuns([...this.runs.values()]), folders: [...this.folders] }
    }
  }

  private planCall(call: Call, lower: string): void {
    const next = applyPlanCall(this.plan, call.name, call.input, undefined, call.at)
    if (!next) return
    if (lower === 'taskcreate' && call.id !== '') {
      // A placeholder only this call owns until its result gives the real id: two numbered guesses could collide.
      const placeholder = `~${call.id}`
      this.pendingTasks.set(call.id, placeholder)
      this.plan = { ...next, steps: next.steps.map((step, at) => (at === next.steps.length - 1 ? { ...step, id: placeholder } : step)) }
      return
    }
    this.plan = next
  }

  private fileCall(call: Call, lower: string): void {
    const tool = classifyTool(call.name, call.input)
    if (!tool) return
    const base = { at: call.at, byHelper: call.byHelper }
    if (tool.kind === 'read') {
      if (SEARCH_TOOLS.has(lower)) return
      for (const path of tool.paths) {
        const skill = SKILL_FILE.exec(path)
        if (skill) this.skill(skill[1], 'read', call.at, path)
        else this.touch({ ...base, path, kind: 'read' })
      }
      return
    }
    if (tool.kind !== 'edit') return
    // Write replaces a file whole whether or not it existed; its result says which, so it counts as created only then.
    const added = CREATE_TOOLS.has(lower) ? new Set<string>() : addedFiles(patchBody(call.input) || commandOf(call.input))
    for (const edit of tool.edits) {
      this.touch({ ...base, path: edit.path, kind: added.has(fileKey(edit.path)) ? 'create' : 'edit', added: edit.added, removed: edit.removed })
      if (CREATE_TOOLS.has(lower) && call.id !== '') this.pendingWrites.set(call.id, edit.path)
    }
  }
}

const commandOf = (input: Json): string => shellCommand(input).text

/** Overlapping windows as one, oldest first, the newest INVENTORY_MAX_RUNS; an open window (to 0) runs to now. */
export function mergeRuns(runs: readonly CommandWindow[]): CommandWindow[] {
  const end = (run: CommandWindow): number => (run.to === 0 ? Infinity : run.to)
  const out: CommandWindow[] = []
  for (const run of [...runs].sort((a, b) => a.from - b.from)) {
    const last = out[out.length - 1]
    if (last && run.from <= end(last)) {
      if (end(run) > end(last)) last.to = run.to
    } else out.push({ from: run.from, to: run.to })
  }
  return out.slice(-INVENTORY_MAX_RUNS)
}

/** Files an apply_patch body adds whole. */
function addedFiles(patch: string): Set<string> {
  return new Set([...patch.matchAll(ADDED_FILE)].map((match) => fileKey(match[1].trim())))
}

function claudeRecord(builder: InventoryBuilder, record: Json): void {
  const at = asTime(record.timestamp) ?? 0
  builder.noteTime(at)
  const byHelper = record.isSidechain === true
  const message = isRecord(record.message) ? record.message : {}
  const content = message.content
  if (record.type === 'attachment' && !byHelper && isRecord(record.attachment) && record.attachment.type === 'deferred_tools_delta' && Array.isArray(record.attachment.failedMcpServers)) {
    builder.serversFailed(record.attachment.failedMcpServers, at)
    return
  }
  if (typeof record.cwd === 'string' && !byHelper) builder.setCwd(record.cwd)
  if (record.type === 'user') {
    const text = blockText(content, ['text'])
    if (!byHelper && record.isMeta !== true) {
      const command = COMMAND_NAME.exec(text)
      if (command) builder.typedCommand(command[1], at)
      builder.pullsMentioned(text, at)
    }
    if (!byHelper) {
      const notes = parseTaskNotifications(text)
      builder.helperEnded(notes)
      builder.tasksEnded(notes.map((note) => note.id), at)
    }
    const ran = record.isMeta === true ? SKILL_DIR.exec(text) : null
    if (ran) builder.skillRan(ran[1], str(record.sourceToolUseID), at)
    if (!Array.isArray(content)) return
    for (const part of content) {
      if (isRecord(part) && part.type === 'tool_result') builder.result(str(part.tool_use_id), part.is_error === true, record.toolUseResult, blockText(part.content, ['text']), at)
    }
    return
  }
  if (record.type !== 'assistant') return
  if (!byHelper) builder.replied()
  builder.pullsMentioned(blockText(content, ['text']), at)
  if (!Array.isArray(content)) return
  for (const part of content) {
    if (!isRecord(part) || part.type !== 'tool_use') continue
    builder.call({ id: str(part.id), name: str(part.name), input: isRecord(part.input) ? part.input : {}, at, byHelper })
  }
}

/** Finished Codex items: tool activity, file changes and PR links in messages. */
function codexItem(builder: InventoryBuilder, item: Json, at: number): void {
  const id = str(item.id)
  if (item.type === 'UserMessage' || item.type === 'AgentMessage') {
    builder.pullsMentioned(blockText(item.content, ['text', 'input_text', 'output_text']), at)
    return
  }
  if (item.type === 'CommandExecution') {
    if (typeof item.cwd === 'string') builder.setCwd(item.cwd)
    const shell = shellCommand(item)
    const code = typeof item.exit_code === 'number' ? item.exit_code : 0
    const took = [item.duration_ms, item.durationMs].find((value): value is number => typeof value === 'number' && value >= 0)
    const ran = { from: took === undefined ? builder.lastAt(at) : at - took, to: at }
    const failed = item.status === 'failed' || code !== 0
    builder.commandRun(id, shell.text, '', shell.dialect, at, false, failed, ran)
    const text = pullText(item.aggregated_output ?? item.aggregatedOutput ?? item.output)
    builder.shellPull(id, shell.text, at, { failed, text }, undefined, shell.dialect)
    return
  }
  if (item.type === 'McpToolCall') {
    const result = isRecord(item.result) ? item.result : {}
    builder.connector(id, str(item.server), str(item.tool), item.arguments, at, false, result.isError === true || item.status === 'failed')
    builder.result(id, result.isError === true || item.status === 'failed', result, pullText(result), at)
    return
  }
  if (item.type !== 'FileChange' || item.status === 'failed') return
  const changes = isRecord(item.changes) ? Object.entries(item.changes) : []
  for (const [path, change] of changes) {
    if (!isRecord(change) || change.type === 'delete') continue
    const diff = str(change.unified_diff).split('\n')
    const added = diff.filter((line) => line.startsWith('+') && !line.startsWith('+++')).length
    const removed = diff.filter((line) => line.startsWith('-') && !line.startsWith('---')).length
    const content = str(change.content)
    builder.touch({ path, kind: change.type === 'add' ? 'create' : 'edit', added: added || (content ? content.split('\n').length : 0), removed, at, byHelper: false })
  }
  if (changes.length > 0) return
  const patch = str(item.patch)
  const created = addedFiles(patch)
  for (const part of parsePatch(patch)) builder.touch({ path: part.path, kind: created.has(fileKey(part.path)) ? 'create' : 'edit', added: part.added, removed: part.removed, at, byHelper: false })
}

const isItem = (record: Json): boolean => record.type === 'event_msg' && isRecord(record.payload) && record.payload.type === 'item_completed' && isRecord(record.payload.item) && ['CommandExecution', 'McpToolCall', 'FileChange'].includes(str(record.payload.item.type))

/**
 * Codex writes tool calls as response items, and newer versions also as finished items. When a log has
 * finished items they are the record of MCP calls and file changes, so the response items are not counted twice.
 */
function codexRecord(builder: InventoryBuilder, record: Json, hasItems: boolean): void {
  const payload = isRecord(record.payload) ? record.payload : {}
  const at = asTime(record.timestamp) ?? 0
  builder.noteTime(at)
  if ((record.type === 'session_meta' || record.type === 'turn_context') && typeof payload.cwd === 'string') builder.setCwd(payload.cwd)
  if (record.type === 'event_msg') {
    if (payload.type === 'user_message' || payload.type === 'agent_message') builder.pullsMentioned(str(payload.message), at)
    if (payload.type === 'item_completed' && isRecord(payload.item)) codexItem(builder, payload.item, at)
    else if (payload.type === 'mcp_tool_call_end' && isRecord(payload.invocation) && !hasItems) {
      const call = payload.invocation
      const result = isRecord(payload.result) ? payload.result : {}
      builder.connector(str(payload.call_id), str(call.server), str(call.tool), call.arguments, at, false, 'Err' in result || (isRecord(result.Ok) && result.Ok.isError === true))
      builder.result(str(payload.call_id), 'Err' in result || (isRecord(result.Ok) && result.Ok.isError === true), result, pullText(result), at)
    }
    return
  }
  if (record.type !== 'response_item') return
  if (payload.type === 'message' && (payload.role === 'user' || payload.role === 'assistant')) builder.pullsMentioned(blockText(payload.content, ['input_text', 'output_text', 'text']), at)
  if (payload.type === 'function_call_output' || payload.type === 'custom_tool_call_output') return builder.result(str(payload.call_id), pullOutputFailed(payload.output), payload.output, pullText(payload.output), at)
  const tool = codexTool(payload)
  if (!tool) return
  const name = str(tool.name)
  const lower = name.toLowerCase()
  if (hasItems && !PLAN_TOOLS.has(lower)) return
  const input = parseJson(tool.input)
  builder.call({ id: str(payload.call_id ?? payload.id), name, input: isRecord(input) ? input : typeof input === 'string' ? { input } : {}, at, byHelper: false })
}

/** An Antigravity tool call in the names the builder already understands: a shell command, a file written or read, a plan. */
function agyCall(call: AgyToolCall): { name: string; input: Json } {
  const { name, args } = call
  const path = str(args.Path) || str(args.AbsolutePath) || str(args.TargetFile) || str(args.File)
  if (name === 'run_command') return { name: 'Bash', input: { command: str(args.CommandLine), description: str(args.toolSummary) } }
  if (name === 'update_steps') {
    const steps = Array.isArray(args.steps) ? args.steps.filter(isRecord) : []
    return { name: 'TodoWrite', input: { todos: steps.map((step) => ({ content: str(step.title), activeForm: str(step.title), status: str(step.status) })) } }
  }
  if (name === 'read_file') return { name: 'Read', input: { file_path: path } }
  if (/write|create/i.test(name) && path !== '') return { name: 'Write', input: { file_path: path, content: str(args.Content) } }
  if (/edit|replace|patch/i.test(name) && path !== '') return { name: 'Edit', input: { file_path: path, old_string: '', new_string: str(args.ReplacementContent) } }
  return { name, input: args }
}

/** One Antigravity transcript step: a planner step carries the calls, and the steps after it carry their outputs in order. */
function agyRecord(builder: InventoryBuilder, record: Json, waiting: string[]): void {
  const at = asTime(record.created_at) ?? 0
  const step = typeof record.step_index === 'number' ? record.step_index : 0
  builder.noteTime(at)
  if (record.type === 'USER_INPUT') return builder.pullsMentioned(agyUserText(record.content), at)
  if (record.type === 'GENERIC') {
    const id = waiting.shift()
    if (id !== undefined) builder.result(id, record.status === 'ERROR', undefined, str(record.content), at)
    return
  }
  if (record.type !== 'PLANNER_RESPONSE') return
  builder.replied()
  builder.pullsMentioned(str(record.content), at)
  agyToolCalls(record).forEach((call, index) => {
    const id = `c${step}.${index}`
    const mapped = agyCall(call)
    builder.call({ id, name: mapped.name, input: mapped.input, at, byHelper: false })
    waiting.push(id)
  })
}

export function createInventoryParser(agent: InventoryAgent): InventoryParser {
  const builder = new InventoryBuilder()
  let hasItems = false
  const waiting: string[] = []
  return {
    feed(text) {
      const all = records(text)
      if (agent === 'agy') {
        for (const record of all) agyRecord(builder, record, waiting)
        return
      }
      if (agent === 'claude') {
        for (const record of all) claudeRecord(builder, record)
        return
      }
      hasItems = hasItems || all.some(isItem)
      for (const record of all) codexRecord(builder, record, hasItems)
    },
    snapshot: () => builder.snapshot()
  }
}

/** The inventory of a whole log in one go. */
export function parseInventory(agent: InventoryAgent, text: string): ChatInventory {
  const parser = createInventoryParser(agent)
  parser.feed(text)
  return parser.snapshot()
}

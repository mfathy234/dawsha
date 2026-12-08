import { join } from 'node:path'
import type { AgentKind } from '../shared/types'
import type { McpServerFull } from '../shared/mcp'
import { AGENT_LABEL, hasErrors, validateDraft, type McpDraft, type McpDraftErrors, type McpDraftScope } from '../shared/mcpDraft'
import { jsonEntry, restoreSecrets } from '../shared/mcpEntry'
import { addCodexServer, removeCodexServer, replaceCodexServer } from '../shared/mcpCodexEdit'
import { editJsonServers, type JsonEdit, type JsonPlace } from '../shared/mcpJsonEdit'
import { normalPath } from '../shared/mcpJson'
import { createFile, fileExists, readSnapshot, saveAtomically } from './mcpFiles'
import { listMcpServers, type McpPaths, type McpProject } from './mcpServers'

export type WriteOutcome = { ok: true } | { ok: false; error: string; errors?: McpDraftErrors }
type Edited = { ok: true; text: string } | { ok: false; error: string }
type Op = { type: 'add'; draft: McpDraft } | { type: 'replace'; from: string; draft: McpDraft } | { type: 'remove'; name: string }

interface Target {
  agent: AgentKind
  file: string
  place: JsonPlace
  /** The start of the ids of every server in this file and map. */
  prefix: string
  scopeLabel: string
}

function targetFor(agent: AgentKind, scope: McpDraftScope, project: McpProject | null, paths: McpPaths): Target | null {
  if (agent === 'codex') return { agent, file: paths.codexToml, place: { kind: 'root' }, prefix: 'codex:user:', scopeLabel: 'User' }
  if (agent === 'gemini') return { agent, file: paths.geminiJson, place: { kind: 'root' }, prefix: 'gemini:user:', scopeLabel: 'User' }
  if (scope === 'user') return { agent, file: paths.claudeJson, place: { kind: 'root' }, prefix: 'claude:user:', scopeLabel: 'User' }
  if (!project) return null
  const id = normalPath(project.folder)
  if (scope === 'project') return { agent, file: paths.claudeJson, place: { kind: 'project', folder: project.folder }, prefix: `claude:local:${id}:`, scopeLabel: project.name }
  return { agent, file: join(project.folder, '.mcp.json'), place: { kind: 'root' }, prefix: `claude:mcpjson:${id}:`, scopeLabel: `${project.name} (.mcp.json)` }
}

function applyOp(target: Target, text: string | null, op: Op): Edited {
  if (target.agent === 'codex') {
    if (op.type === 'add') return addCodexServer(text, op.draft.name, op.draft)
    if (text === null) return { ok: false, error: 'That server is no longer in the file.' }
    return op.type === 'replace' ? replaceCodexServer(text, op.from, op.draft.name, op.draft) : removeCodexServer(text, op.name)
  }
  const agent = target.agent === 'gemini' ? 'gemini' : 'claude'
  const edit: JsonEdit =
    op.type === 'remove' ? { type: 'remove', name: op.name } : op.type === 'add' ? { type: 'add', name: op.draft.name, entry: jsonEntry(agent, op.draft) } : { type: 'replace', from: op.from, name: op.draft.name, entry: jsonEntry(agent, op.draft) }
  return editJsonServers(text, target.place, edit)
}

async function writeOp(target: Target, op: Op): Promise<WriteOutcome> {
  const before = await readSnapshot(target.file)
  if (!before && (op.type !== 'add' || (await fileExists(target.file)))) return { ok: false, error: `${target.file.split(/[\\/]/).pop()} could not be read. Nothing was changed.` }
  const edited = applyOp(target, before?.text ?? null, op)
  if (!edited.ok) return edited
  return before ? saveAtomically(target.file, edited.text, before) : createFile(target.file, edited.text)
}

const taken = (servers: readonly McpServerFull[], target: Target, name: string): boolean => servers.some((server) => server.id.startsWith(target.prefix) && server.name === name)

const takenMessage = (target: Target, name: string): string => `${AGENT_LABEL[target.agent]} already has a server called ${name} (${target.scopeLabel}). Pick another name, or edit that one.`

/** Adds the server to each chosen agent's own file. Everything is checked first, so a bad draft writes nothing. */
export async function addMcpServer(paths: McpPaths, projects: readonly McpProject[], draft: McpDraft): Promise<WriteOutcome> {
  const errors = validateDraft(draft)
  if (hasErrors(errors)) return { ok: false, error: 'Fix the highlighted fields.', errors }
  const project = projects.find((item) => item.id === draft.projectId) ?? null
  const targets = draft.agents.map((agent) => targetFor(agent, draft.scope, project, paths))
  if (targets.some((target) => !target)) return { ok: false, error: 'That project is not in Dawsha.', errors: { scope: 'Choose a project.' } }
  const servers = await listMcpServers(paths, projects)
  const clash = (targets as Target[]).find((target) => taken(servers, target, draft.name))
  if (clash) return { ok: false, error: takenMessage(clash, draft.name), errors: { name: takenMessage(clash, draft.name) } }
  const done: string[] = []
  for (const target of targets as Target[]) {
    const result = await writeOp(target, { type: 'add', draft })
    if (!result.ok) return { ok: false, error: done.length > 0 ? `Added to ${done.join(' and ')}, but ${AGENT_LABEL[target.agent]} failed: ${result.error} Untick ${done.join(' and ')} and try again.` : result.error }
    done.push(AGENT_LABEL[target.agent])
  }
  return { ok: true }
}

function scopeOf(server: McpServerFull): McpDraftScope {
  return server.id.startsWith('claude:local:') ? 'project' : server.id.startsWith('claude:mcpjson:') ? 'shared' : 'user'
}

function serverTarget(server: McpServerFull, projects: readonly McpProject[], paths: McpPaths): { target: Target; project: McpProject | null } | null {
  const scope = scopeOf(server)
  const project = scope === 'user' ? null : (projects.find((item) => server.id.startsWith(`claude:${scope === 'project' ? 'local' : 'mcpjson'}:${normalPath(item.folder)}:`)) ?? null)
  const target = targetFor(server.agent, scope, project, paths)
  return target ? { target, project } : null
}

/** Rewrites one listed server from the form. The agent and scope stay; unchanged secrets are kept from the file. */
export async function editMcpServer(paths: McpPaths, projects: readonly McpProject[], id: string, draft: McpDraft): Promise<WriteOutcome> {
  const servers = await listMcpServers(paths, projects)
  const server = servers.find((item) => item.id === id)
  const found = server ? serverTarget(server, projects, paths) : null
  if (!server || !found) return { ok: false, error: 'That server is no longer listed.' }
  const restored = restoreSecrets({ ...draft, agents: [server.agent], scope: scopeOf(server), projectId: found.project?.id ?? 'none' }, server)
  if (!restored) return { ok: false, error: 'A saved value could not be found. Reopen the form and try again.' }
  const errors = validateDraft(restored)
  if (hasErrors(errors)) return { ok: false, error: 'Fix the highlighted fields.', errors }
  if (restored.name !== server.name && taken(servers, found.target, restored.name)) return { ok: false, error: takenMessage(found.target, restored.name), errors: { name: takenMessage(found.target, restored.name) } }
  return writeOp(found.target, { type: 'replace', from: server.name, draft: restored })
}

/** Removes one listed server from its own file. Nothing else in the file changes. */
export async function removeMcpServer(paths: McpPaths, projects: readonly McpProject[], id: string): Promise<WriteOutcome> {
  const server = (await listMcpServers(paths, projects)).find((item) => item.id === id)
  const found = server ? serverTarget(server, projects, paths) : null
  if (!server || !found) return { ok: false, error: 'That server is no longer listed.' }
  return writeOp(found.target, { type: 'remove', name: server.name })
}

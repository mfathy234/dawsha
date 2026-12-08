import { normalPath } from './mcpJson'
import { MANAGED_JSON_KEYS } from './mcpEntry'

type Json = Record<string, unknown>
type Edited = { ok: true; text: string } | { ok: false; error: string }

const isObject = (value: unknown): value is Json => typeof value === 'object' && value !== null && !Array.isArray(value)

/** Where a file keeps its `mcpServers` map: at the top, or under one project of ~/.claude.json. */
export type JsonPlace = { kind: 'root' } | { kind: 'project'; folder: string }

export type JsonEdit =
  | { type: 'add'; name: string; entry: Json }
  | { type: 'replace'; from: string; name: string; entry: Json }
  | { type: 'remove'; name: string }

const UNREADABLE = 'Dawsha could not read this file as plain JSON (it may have comments). Nothing was changed; edit it by hand.'

function indentOf(text: string): string | number {
  const match = /\n([ \t]+)"/.exec(text)
  return match ? match[1] : text.includes('\n') ? 2 : 0
}

function parseRoot(text: string | null): Json | null {
  if (text === null || text.trim() === '') return {}
  try {
    const root: unknown = JSON.parse(text)
    return isObject(root) ? root : null
  } catch {
    return null
  }
}

/** The map with the edit applied. Order is kept, and a replaced entry keeps the keys Dawsha does not manage. */
function editMap(map: Json, edit: JsonEdit): Json | string {
  if (edit.type === 'add') return edit.name in map ? `${edit.name} is already in this file.` : { ...map, [edit.name]: edit.entry }
  const from = edit.type === 'remove' ? edit.name : edit.from
  if (!(from in map)) return 'That server is no longer in the file.'
  if (edit.type === 'remove') return Object.fromEntries(Object.entries(map).filter(([key]) => key !== from))
  if (edit.name !== from && edit.name in map) return `${edit.name} is already in this file.`
  const current = isObject(map[from]) ? map[from] : {}
  const kept = Object.fromEntries(Object.entries(current).filter(([key]) => !MANAGED_JSON_KEYS.includes(key)))
  return Object.fromEntries(Object.entries(map).map(([key, value]) => (key === from ? [edit.name, { ...edit.entry, ...kept }] : [key, value])))
}

/** The project's `disabledMcpServers` list without a removed server, and with a renamed one under its new name. */
function tidyDisabled(project: Json, edit: JsonEdit): Json {
  const gone = edit.type === 'remove' ? edit.name : edit.type === 'replace' ? edit.from : null
  if (gone === null || !Array.isArray(project.disabledMcpServers)) return project
  const list = project.disabledMcpServers.map(String)
  const next = list.flatMap((item) => (item !== gone ? [item] : edit.type === 'replace' ? [edit.name] : []))
  const { disabledMcpServers: _old, ...others } = project
  return next.length > 0 ? { ...project, disabledMcpServers: next } : others
}

function withMap(root: Json, place: JsonPlace, edit: JsonEdit): Json | string {
  if (place.kind === 'root') {
    const next = editMap(isObject(root.mcpServers) ? root.mcpServers : {}, edit)
    return typeof next === 'string' ? next : { ...root, mcpServers: next }
  }
  const projects = isObject(root.projects) ? root.projects : {}
  const id = normalPath(place.folder)
  const path = Object.keys(projects).find((key) => normalPath(key) === id) ?? place.folder.replace(/\\/g, '/')
  const project = isObject(projects[path]) ? (projects[path] as Json) : {}
  const next = editMap(isObject(project.mcpServers) ? project.mcpServers : {}, edit)
  return typeof next === 'string' ? next : { ...root, projects: { ...projects, [path]: tidyDisabled({ ...project, mcpServers: next }, edit) } }
}

/** The file text with one server added, replaced or removed. Only that entry changes; every other key and the file's indent stay. Fails on a file that is not plain JSON, so comments are never lost. */
export function editJsonServers(text: string | null, place: JsonPlace, edit: JsonEdit): Edited {
  const root = parseRoot(text)
  if (!root) return { ok: false, error: UNREADABLE }
  const next = withMap(root, place, edit)
  if (typeof next === 'string') return { ok: false, error: next }
  const tail = text === null || text.endsWith('\n') || text.trim() === '' ? '\n' : ''
  return { ok: true, text: JSON.stringify(next, null, text === null ? 2 : indentOf(text)) + tail }
}

import { proseText, readSections, sectionLines, type Section } from './missionImport'
import { allowedPath, impacted, type Plan } from './missions'
import { MISSION_DOCUMENT_BYTES, MISSION_DOCUMENT_CHARS, MISSION_TEXT_CHARS } from './missionLimits'
import type { MissionTask } from './missions'

export interface Inventory {
  root: string
  head: string
  files: string[]
}

/** Rejects binary text, hidden direction marks and likely credentials, at any length. */
export function screenText(text: string) {
  if (typeof text !== 'string' || !text.trim() || /[\0\u202a-\u202e\u2066-\u2069]/.test(text)) {
    throw new Error('Use plain text without control characters.')
  }
  if (/-----BEGIN [^-\n]*PRIVATE KEY|Bearer\s+\S+|(?:api[_-]?key|password|token|secret)["']?\s*[:=]\s*\S|(?:gh[pousr]_|github_pat_|sk-|AKIA)[\w-]{12,}|:\/\/[^/\s]+:[^/\s]+@/i.test(text)) {
    throw new Error('Remove possible credentials before planning.')
  }
  return text.trim()
}

export function sourceText(text: string) {
  if (typeof text !== 'string' || text.length > MISSION_DOCUMENT_CHARS || new TextEncoder().encode(text).length > MISSION_DOCUMENT_BYTES) {
    throw new Error(`Use plain text with 1 to ${MISSION_DOCUMENT_CHARS.toLocaleString('en-US')} characters and at most ${MISSION_DOCUMENT_BYTES.toLocaleString('en-US')} UTF-8 bytes.`)
  }
  return screenText(text)
}

function stem(path: string) {
  return path.split('/').at(-1)!.split('.')[0].toLowerCase()
}

type Scope = Pick<Plan, 'tasks' | 'bases' | 'constraints'>

export function planImpact(before: Scope, after: Scope) {
  const changed = (scope: Scope, baseline: Scope) => {
    const original = new Map(baseline.tasks.map(t => [t.id,JSON.stringify(t)]))
    const edited = scope.tasks.filter(t => scope.constraints !== baseline.constraints ||
      scope.bases?.[t.repo] !== baseline.bases?.[t.repo] || original.get(t.id) !== JSON.stringify(t))
    return impacted(scope.tasks, edited.map(t => t.id))
  }
  return [...new Set([...changed(before,after), ...changed(after,before)])]
}

function indexFiles(repos: Inventory[]) {
  type Match = {path: string; repo: Inventory}
  const index = new Map<string, Match[]>()
  const tests = new Map<Inventory, Map<string,string[]>>()
  for (const repo of repos) {
    const suite = new Map<string,string[]>()
    tests.set(repo,suite)
    for (const path of repo.files) {
      if (!allowedPath(path)) continue
      const match = {path,repo}
      const key = stem(path)
      const add = (name: string) => {
        const rows = index.get(name) ?? []
        rows.push(match)
        index.set(name,rows)
      }
      add('path:' + path.toLowerCase())
      if (/[.](test|spec)[.]/i.test(path)) {
        const files = suite.get(key) ?? []
        files.push(path)
        suite.set(key,files)
      } else if (key.length > 2) add('stem:' + key)
    }
  }
  return { index, tests }
}

interface Draft {
  /** The whole description: it is what the workers receive. */
  text: string
  /** The task's own words, used to match files. */
  own: string
  section: Section
  tests: string[]
  paths: string[]
}

const firstLine = (text: string) => text.split('\n')[0]


function listDrafts(sections: Section[], questions: string[], context: string[]): Draft[] {
  return sections.filter(s => s.kind === 'work').flatMap(section => {
    const intro = proseText(section.prose)
    if (!section.items.length) {
      if (intro) context.push(section.heading ? section.heading + ': ' + intro : intro)
      return []
    }
    return section.items.flatMap(item => {
      const own = proseText(item.lines)
      if (item.done || !own) return []
      if (item.lines.length === 1 && own.endsWith('?')) { questions.push(own); return [] }
      const full = intro ? own + '\n\n' + intro : own
      if (full.length > MISSION_TEXT_CHARS && intro) context.push(intro)
      return [{text: full.length > MISSION_TEXT_CHARS ? own : full, own, section, tests: item.tests, paths: item.paths}]
    })
  })
}

function proseDrafts(sections: Section[], context: string[]): Draft[] {
  const written = sections.filter(s => s.kind === 'work' && proseText(s.prose))
  const headed = written.filter(s => s.heading)
  const draft = (text: string, section: Section) => ({text, own: text, section, tests: [], paths: []})
  if (!headed.length) return written.flatMap(s => s.prose.filter(Boolean).map(line => draft(line,s)))
  return written.flatMap(section => {
    const body = proseText(section.prose)
    // Text above the sections, or under the document title, describes the whole plan.
    if (!section.heading || (section.level === 1 && headed.length > 1)) {
      context.push(body)
      return []
    }
    return [draft(section.heading + '\n\n' + body,section)]
  })
}

/** Criteria and file sections apply to the tasks under the same parent heading, or to all of them. */
function shared(sections: Section[], draft: Draft, drafts: Draft[], kind: 'tests' | 'paths') {
  return sections.filter(s => s.kind === kind).flatMap(s => {
    const parent = s.trail.filter(p => p.kind === 'work').at(-1)
    const under = (d: Draft) => !parent || d.section.trail.includes(parent)
    return under(draft) || !drafts.some(under) ? sectionLines(s) : []
  })
}

function namedPaths(lines: string[], questions: string[]) {
  return [...new Set(lines.flatMap(line => {
    const quoted = [...line.matchAll(/\x60([^\x60]+)\x60/g)].map(m => m[1])
    const found = (quoted.length ? quoted : [line.split(/\s/)[0]])
      .map(p => p.replace(/^\.\//,'').replace(/[,;:/]+$/,''))
      .filter(p => /[./]/.test(p) && allowedPath(p))
    if (!found.length) questions.push('Not a usable file path: ' + line)
    return found
  }))]
}

export function analyze(source: string, repos: Inventory[]) {
  const {sections,questions} = readSections(sourceText(source))
  if (!repos.length || repos.length > 10) throw new Error('Choose one to ten repositories.')
  const context: string[] = []
  const hasList = sections.some(s => s.kind === 'work' && s.items.length)
  const drafts = hasList ? listDrafts(sections,questions,context) : proseDrafts(sections,context)
  if (!drafts.length) throw new Error('Add a goal or unfinished tasks.')
  if (drafts.length > 250 || drafts.some(d => d.text.length > MISSION_TEXT_CHARS)) throw new Error('Split this plan into smaller tasks.')
  const files = indexFiles(repos)
  const tasks: MissionTask[] = []
  for (const draft of drafts) {
    const id = 't' + (tasks.length+1)
    const milestone = draft.section.trail.filter(s => s.kind === 'work').at(-1)?.heading || 'Implementation'
    const named = namedPaths([...draft.paths,...shared(sections,draft,drafts,'paths')],questions)
    const words = new Set([...named,draft.own].join(' ').toLowerCase().match(/[\w@./+-]+/g)?.map(s => s.replace(/\.$/,'')))
    const find = (prefix: string) => [...words].flatMap(word => files.index.get(prefix + word) ?? [])
    const direct = find('path:')
    const matches = direct.length || named.length ? direct : find('stem:')
    const found = new Set(matches.map(m => m.repo))
    const repo = found.size === 1 ? matches[0].repo : named.length && repos.length === 1 ? repos[0] : undefined
    // Paths written in the document win, including files that do not exist yet.
    const paths = named.length ? named : repo && matches.length <= 10 ? matches.map(m => m.path) : []
    if (!paths.length) questions.push('Which repository and paths should ' + id + ' own?')
    const written = [...draft.tests.map(t => t.trim()).filter(Boolean),...shared(sections,draft,drafts,'tests')]
    const suites = written.length || !repo ? [] : paths.flatMap(p => files.tests.get(repo)?.get(stem(p)) ?? [])
    const fallback = 'Reviewer confirms: ' + draft.own.split('\n\n')[0].replace(/\s+/g,' ').slice(0,MISSION_TEXT_CHARS - 100)
    const checks = [...new Set(written.length ? written : suites.length ? suites : [fallback])].slice(0,50)
    const previous = tasks.at(-1)?.milestone
    const needs = !previous ? [] : previous === milestone ? [...tasks.at(-1)!.needs] :
      tasks.filter(t => t.milestone === previous).map(t => t.id)
    tasks.push({id,title:draft.text,milestone,repo:repo?.root ?? '',paths,tests:checks,needs,minutes:15 + paths.length * 15,quota:5})
  }
  const limits = sections.filter(s => s.kind === 'constraints').flatMap(s => {
    const lines = sectionLines(s)
    return lines.length ? [s.heading + ': ' + lines.join('; ')] : []
  })
  const constraints = [...context,...limits].join('\n')
  const title = sections.find(s => s.heading && s.level < 7 && s.kind === 'work')?.heading || firstLine(tasks[0].title)
  return {tasks,questions,constraints,title:title.slice(0,200)}
}

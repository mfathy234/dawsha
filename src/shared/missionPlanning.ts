import { allowedPath, impacted, type Plan } from './missions'
import type { MissionTask } from './missions'

export interface Inventory {
  root: string
  head: string
  files: string[]
}

export function sourceText(text: string) {
  if (typeof text !== 'string' || text.length > 100000 || !text.trim() || /[\0\u202a-\u202e\u2066-\u2069]/.test(text)) {
    throw new Error('Use plain text with 1 to 100,000 characters.')
  }
  if (/-----BEGIN [^-\n]*PRIVATE KEY|Bearer\s+\S+|(?:api[_-]?key|password|token|secret)["']?\s*[:=]\s*\S|(?:gh[pousr]_|github_pat_|sk-|AKIA)[\w-]{12,}|:\/\/[^/\s]+:[^/\s]+@/i.test(text)) {
    throw new Error('Remove possible credentials before planning.')
  }
  return text.trim()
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

export function analyze(source: string, repos: Inventory[]) {
  let fenced = false
  const lines = sourceText(source).split(/\r?\n/).map(s => s.trim()).filter(line => {
    if (/^(\x60{3}|~~~)/.test(line)) { fenced = !fenced; return false }
    return line && !fenced
  })
  if (!repos.length || repos.length > 10) throw new Error('Choose one to ten repositories.')
  const tasks: MissionTask[] = []
  const questions: string[] = []
  const hasList = lines.some(s => /^(?:[-*+]|\d+[.)])\s+/.test(s))
  let milestone = 'Implementation'
  const files = indexFiles(repos)
  for (const line of lines) {
    if (/^#+\s/.test(line)) { milestone = line.replace(/^#+\s+/,''); continue }
    const plain = line.replace(/^(?:[-*+]|\d+[.)])\s+/,'')
    if (/^\[x\]/i.test(plain)) continue
    if (plain.endsWith('?')) { questions.push(plain); continue }
    if (hasList && plain === line) continue
    const title = plain.replace(/^\[ \]\s*/,'')
    if (!title) continue
    if (tasks.length >= 250 || title.length > 2000) throw new Error('Split this plan into smaller tasks.')
    const words = new Set(title.toLowerCase().match(/[\w@./+-]+/g)?.map(s => s.replace(/\.$/,'')))
    const find = (prefix: string) => [...words].flatMap(word => files.index.get(prefix + word) ?? [])
    const direct = find('path:')
    const matches = direct.length ? direct : find('stem:')
    const repo = new Set(matches.map(m => m.repo)).size === 1 ? matches[0].repo : undefined
    const id = 't' + (tasks.length+1)
    const paths = repo && matches.length <= 10 ? matches.map(m => m.path) : []
    if (!paths.length) questions.push('Which repository and paths should ' + id + ' own?')
    const tests = repo ? [...new Set(paths.flatMap(p => files.tests.get(repo)?.get(stem(p)) ?? []))].slice(0,50) : []
    const previous = tasks.at(-1)?.milestone
    const needs = !previous ? [] : previous === milestone ? [...tasks.at(-1)!.needs] :
      tasks.filter(t => t.milestone === previous).map(t => t.id)
    tasks.push({id,title,milestone,repo:repo?.root ?? '',paths,tests,needs,minutes:15 + paths.length * 15,quota:5})
  }
  if (!tasks.length) throw new Error('Add a goal or unfinished tasks.')
  return {tasks,questions}
}

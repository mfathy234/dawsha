import type { TestCase, TestOutcome, TestResult } from './testingIpc'

const ENTITIES: Record<string, string> = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" }

export function xmlText(value: string): string {
  return value
    .replace(/<!\[CDATA\[([\s\S]*?)\]\]>/g, '$1')
    .replace(/&(#x[0-9a-f]+|#\d+|amp|lt|gt|quot|apos);/gi, (_all, code: string) => {
      if (code[0] !== '#') return ENTITIES[code.toLowerCase()] ?? _all
      const point = code[1].toLowerCase() === 'x' ? parseInt(code.slice(2), 16) : parseInt(code.slice(1), 10)
      return Number.isFinite(point) && point > 0 && point < 0x110000 ? String.fromCodePoint(point) : _all
    })
}

export function xmlAttrs(source: string): Record<string, string> {
  const attrs: Record<string, string> = {}
  for (const match of source.matchAll(/([\w:.-]+)\s*=\s*"([^"]*)"/g)) attrs[match[1]] = xmlText(match[2])
  return attrs
}

function xmlChild(body: string, tag: string): string | undefined {
  const match = body.match(new RegExp(`<${tag}\\b[^>]*>([\\s\\S]*?)</${tag}>`))
  return match ? xmlText(match[1]).trim() : undefined
}

const RANK: Record<TestOutcome, number> = { skip: 0, pass: 1, fail: 2 }

/** Several rows with one id (a theory's cases) become one result: the worst outcome wins and times add up. */
export function mergeResults(results: readonly TestResult[]): TestResult[] {
  const byId = new Map<string, TestResult>()
  for (const next of results) {
    const known = byId.get(next.id)
    if (!known) {
      byId.set(next.id, next)
      continue
    }
    const worse = RANK[next.outcome] > RANK[known.outcome] ? next : known
    byId.set(next.id, { ...worse, ms: known.ms + next.ms })
  }
  return [...byId.values()]
}

export function expectedActual(message: string): { expected?: string; actual?: string } {
  const clean = message.replace(/\u001b\[[0-9;]*m/g, '')
  const expected = clean.match(/^\s*Expected(?: value)?:\s*(.+)$/im)?.[1]?.trim()
  const actual = clean.match(/^\s*(?:Actual|But was|Received):\s*(.+)$/im)?.[1]?.trim()
  if (expected !== undefined && actual !== undefined) return { expected, actual }
  const equality = clean.match(/expected\s+(.+?)\s+to (?:be|equal|deeply equal|strictly equal)\s+(.+?)(?:\s+\/\/|\n|$)/i)
  if (equality) return { actual: equality[1].trim(), expected: equality[2].trim() }
  const pyAssert = clean.match(/^\s*(?:E\s+)?assert\s+(.+?)\s+==\s+(.+)$/m)
  if (pyAssert) return { actual: pyAssert[1].trim(), expected: pyAssert[2].trim() }
  return {}
}

/** The first project-file frame of a stack: `in X.cs:line 42`, `(x.ts:12:5)` or `x.py:7:`. */
export function stackLocation(stack: string): { file: string; line: number } | null {
  const lines = stack.split(/\r?\n/)
  for (const line of lines) {
    if (/node_modules|[\\/]dist[\\/]|\bat .*System\.|Microsoft\.|xunit|nunit/i.test(line)) continue
    const dotnet = line.match(/ in (.+?\.\w+):line (\d+)/)
    if (dotnet) return { file: dotnet[1], line: Number(dotnet[2]) }
    const script = line.match(/\(?((?:[A-Za-z]:)?[^()\s:]+\.[cm]?[jt]sx?):(\d+):\d+\)?/)
    if (script) return { file: script[1], line: Number(script[2]) }
    const python = line.match(/((?:[A-Za-z]:)?[^\s:"]+\.py):(\d+)/)
    if (python) return { file: python[1], line: Number(python[2]) }
  }
  return null
}

export function toProjectRelative(file: string, folder: string): string | undefined {
  const flat = file.replace(/\\/g, '/')
  const root = folder.replace(/\\/g, '/').replace(/\/+$/, '')
  if (/^[A-Za-z]:\//.test(flat) || flat.startsWith('/')) {
    const lower = flat.toLowerCase()
    return lower.startsWith(`${root.toLowerCase()}/`) ? flat.slice(root.length + 1) : undefined
  }
  return flat.replace(/^\.\//, '')
}

function withDetail(result: TestResult, message: string, stack: string, folder: string): TestResult {
  const where = stackLocation(stack || message)
  const file = where ? toProjectRelative(where.file, folder) : undefined
  return { ...result, message: message.slice(0, 4000), ...(stack ? { stack: stack.slice(0, 6000) } : {}), ...expectedActual(message), ...(file && where ? { file, line: where.line } : {}) }
}

function trxOutcome(value: string | undefined): TestOutcome {
  if (value === 'Passed') return 'pass'
  if (value === 'NotExecuted' || value === 'Inconclusive' || value === 'Pending') return 'skip'
  return 'fail'
}

function trxClockMs(duration: string | undefined): number {
  const match = duration?.match(/^(\d+):(\d+):(\d+)(?:\.(\d+))?$/)
  if (!match) return 0
  return Math.round((Number(match[1]) * 3600 + Number(match[2]) * 60 + Number(match[3])) * 1000 + Number(`0.${match[4] ?? '0'}`) * 1000)
}

export function parseTrx(xml: string, folder = ''): TestResult[] {
  const methods = new Map<string, string>()
  for (const unit of xml.matchAll(/<UnitTest\b([^>]*)>([\s\S]*?)<\/UnitTest>/g)) {
    const id = xmlAttrs(unit[1]).id
    const method = unit[2].match(/<TestMethod\b([^>]*)\/?>/)
    if (!id || !method) continue
    const attrs = xmlAttrs(method[1])
    if (attrs.className && attrs.name) methods.set(id, `${attrs.className.split(',')[0]}.${attrs.name}`)
  }
  const results: TestResult[] = []
  for (const match of xml.matchAll(/<UnitTestResult\b([^>]*?)(?:\/>|>([\s\S]*?)<\/UnitTestResult>)/g)) {
    const attrs = xmlAttrs(match[1])
    const body = match[2] ?? ''
    const name = (attrs.testName ?? '').replace(/\(.*$/s, '')
    const id = methods.get(attrs.testId ?? '') ?? name
    if (!id) continue
    const base: TestResult = { id, outcome: trxOutcome(attrs.outcome), ms: trxClockMs(attrs.duration) }
    results.push(base.outcome === 'fail' ? withDetail(base, xmlChild(body, 'Message') ?? '', xmlChild(body, 'StackTrace') ?? '', folder) : base)
  }
  return mergeResults(results)
}

interface JestAssertion { ancestorTitles?: string[]; title?: string; status?: string; duration?: number | null; failureMessages?: string[] }
interface JestFile { name?: string; assertionResults?: JestAssertion[]; message?: string }

/** Vitest and Jest share this JSON report shape. */
export function parseJestJson(text: string, folder: string): TestResult[] {
  let data: { testResults?: JestFile[] }
  try {
    data = JSON.parse(text) as { testResults?: JestFile[] }
  } catch {
    return []
  }
  const results: TestResult[] = []
  for (const file of data.testResults ?? []) {
    const rel = toProjectRelative(file.name ?? '', folder) ?? file.name ?? ''
    for (const test of file.assertionResults ?? []) {
      const id = `${rel}::${[...(test.ancestorTitles ?? []), test.title ?? ''].join(' > ')}`
      const outcome: TestOutcome = test.status === 'passed' ? 'pass' : test.status === 'failed' ? 'fail' : 'skip'
      const base: TestResult = { id, outcome, ms: Math.round(test.duration ?? 0) }
      if (outcome !== 'fail') {
        results.push(base)
        continue
      }
      const message = (test.failureMessages ?? []).join('\n')
      const detailed = withDetail(base, message.split('\n')[0] ?? '', message, folder)
      results.push({ ...detailed, ...expectedActual(message), file: detailed.file ?? rel })
    }
  }
  return results
}

export function parseVitestList(text: string, folder: string): TestCase[] {
  let rows: unknown
  try {
    rows = JSON.parse(text)
  } catch {
    return []
  }
  if (!Array.isArray(rows)) return []
  const tests: TestCase[] = []
  for (const row of rows as Array<{ name?: string; file?: string }>) {
    if (typeof row?.name !== 'string' || typeof row.file !== 'string') continue
    const file = toProjectRelative(row.file, folder) ?? row.file
    const parts = row.name.split(' > ')
    tests.push({ id: `${file}::${row.name}`, framework: 'vitest', name: parts[parts.length - 1], group: parts.slice(0, -1).join(' > ') || file.replace(/^.*\//, ''), file })
  }
  return tests
}

export function parsePytestCollect(text: string): TestCase[] {
  const tests: TestCase[] = []
  for (const line of text.split(/\r?\n/)) {
    const id = line.trim()
    if (!id.includes('::') || /\s/.test(id.split('::')[0])) continue
    const [file, ...rest] = id.split('::')
    const name = rest[rest.length - 1].replace(/\[.*$/, '')
    tests.push({ id: id.replace(/\[.*$/, ''), framework: 'pytest', name, group: rest.length > 1 ? rest.slice(0, -1).join('::') : file.replace(/^.*\//, ''), file })
  }
  const seen = new Set<string>()
  return tests.filter((test) => (seen.has(test.id) ? false : (seen.add(test.id), true)))
}

export function parseJunit(xml: string, knownIds: readonly string[], folder = ''): TestResult[] {
  const results: TestResult[] = []
  for (const match of xml.matchAll(/<testcase\b([^>]*?)(?:\/>|>([\s\S]*?)<\/testcase>)/g)) {
    const attrs = xmlAttrs(match[1])
    const body = match[2] ?? ''
    const name = (attrs.name ?? '').replace(/\[.*$/, '')
    const id = matchPytestId(knownIds, attrs.classname ?? '', name)
    const ms = Math.round(Number(attrs.time ?? 0) * 1000)
    if (/<skipped\b/.test(body)) {
      results.push({ id, outcome: 'skip', ms })
      continue
    }
    const failure = body.match(/<(failure|error)\b([^>]*?)(?:\/>|>([\s\S]*?)<\/\1>)/)
    if (!failure) {
      results.push({ id, outcome: 'pass', ms })
      continue
    }
    const message = xmlAttrs(failure[2]).message ?? ''
    const stack = xmlText(failure[3] ?? '').trim()
    results.push(withDetail({ id, outcome: 'fail', ms }, message || stack.split('\n')[0] || '', stack, folder))
  }
  return mergeResults(results)
}

export function matchPytestId(known: readonly string[], classname: string, name: string): string {
  const modulePath = classname.split('.')
  for (let cut = modulePath.length; cut > 0; cut--) {
    const file = `${modulePath.slice(0, cut).join('/')}.py`
    const klass = modulePath.slice(cut)
    const id = [file, ...klass, name].join('::')
    const hit = known.find((candidate) => candidate === id || candidate.endsWith(`/${id}`))
    if (hit) return hit
  }
  const cut = modulePath.findIndex((part) => /^[A-Z]/.test(part))
  const fileParts = cut < 0 ? modulePath : modulePath.slice(0, cut)
  return [`${fileParts.join('/')}.py`, ...(cut < 0 ? [] : modulePath.slice(cut)), name].join('::')
}

export function parseDotnetList(text: string): TestCase[] {
  const at = text.search(/The following Tests are available:/i)
  if (at < 0) return []
  const tests: TestCase[] = []
  const seen = new Set<string>()
  for (const raw of text.slice(at).split(/\r?\n/).slice(1)) {
    const line = raw.trim()
    if (!line || !/^\s/.test(raw)) continue
    const id = line.replace(/\(.*$/, '')
    if (seen.has(id)) continue
    seen.add(id)
    const dot = id.lastIndexOf('.')
    tests.push({ id, framework: 'dotnet', name: dot < 0 ? id : id.slice(dot + 1), group: dot < 0 ? '' : id.slice(id.lastIndexOf('.', dot - 1) + 1, dot) })
  }
  return tests
}

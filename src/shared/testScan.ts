import type { TestFramework } from './testingIpc'

export interface ScannedTest {
  framework: TestFramework
  name: string
  group: string
  line: number
}

const CS_ATTR = /^\s*\[\s*(Fact|Theory|Test|TestCase|TestMethod|DataTestMethod)\b/
const CS_CLASS = /\b(?:class|record)\s+([A-Za-z_]\w*)/
const CS_METHOD = /\b(?:async\s+)?(?:Task|void|ValueTask|[\w<>\[\]]+)\s+([A-Za-z_]\w*)\s*\(/
const JS_SUITE = /^(\s*)(?:describe|suite)(?:\.\w+)*\s*\(\s*(['"`])(.+?)\2/
const JS_TEST = /^(\s*)(?:it|test)(?:\.\w+)*\s*\(\s*(['"`])(.+?)\2/
const PY_CLASS = /^class\s+(Test\w*)/
const PY_TEST = /^(\s*)(?:async\s+)?def\s+(test_\w*)\s*\(/

export function testFrameworkOfPath(path: string): TestFramework | null {
  if (/\.cs$/i.test(path)) return 'dotnet'
  if (/\.(?:[cm]?[jt]sx?)$/i.test(path)) return 'vitest'
  if (/\.py$/i.test(path)) return 'pytest'
  return null
}

/** The instant tier: finds test declarations by their attribute or function name, with no build and no process. */
export function scanTests(text: string, path: string): ScannedTest[] {
  const framework = testFrameworkOfPath(path)
  if (!framework || text.length > 2_000_000) return []
  const lines = text.split(/\r?\n/)
  if (framework === 'dotnet') return scanCSharp(lines)
  if (framework === 'pytest') return scanPython(lines, path)
  return scanScript(lines)
}

function scanCSharp(lines: string[]): ScannedTest[] {
  const found: ScannedTest[] = []
  let group = ''
  let pending = 0
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]
    const cls = line.match(CS_CLASS)
    if (cls && !/^\s*\[/.test(line) && !/\bnew\b/.test(line)) group = cls[1]
    if (CS_ATTR.test(line)) {
      if (!pending) pending = i + 1
      continue
    }
    if (pending) {
      if (/^\s*\[/.test(line) || !line.trim()) continue
      const method = line.match(CS_METHOD)
      if (method) found.push({ framework: 'dotnet', name: method[1], group, line: i + 1 })
      pending = 0
    }
  }
  return found
}

function scanPython(lines: string[], path: string): ScannedTest[] {
  const found: ScannedTest[] = []
  let group = ''
  for (let i = 0; i < lines.length; i++) {
    const cls = lines[i].match(PY_CLASS)
    if (cls) group = cls[1]
    else if (/^\S/.test(lines[i]) && lines[i].trim()) group = ''
    const test = lines[i].match(PY_TEST)
    if (!test) continue
    if (!test[1] && group) group = ''
    found.push({ framework: 'pytest', name: test[2], group: group || path.replace(/^.*[\\/]/, ''), line: i + 1 })
  }
  return found
}

function scanScript(lines: string[]): ScannedTest[] {
  const found: ScannedTest[] = []
  const stack: Array<{ indent: number; title: string }> = []
  for (let i = 0; i < lines.length; i++) {
    const suite = lines[i].match(JS_SUITE)
    if (suite) {
      while (stack.length && stack[stack.length - 1].indent >= suite[1].length) stack.pop()
      stack.push({ indent: suite[1].length, title: suite[3] })
      continue
    }
    const test = lines[i].match(JS_TEST)
    if (!test) continue
    while (stack.length && stack[stack.length - 1].indent >= test[1].length) stack.pop()
    found.push({ framework: 'vitest', name: test[3], group: stack.map((s) => s.title).join(' > '), line: i + 1 })
  }
  return found
}

/** The id the authoritative tier and the results use for a scanned test, so both tiers meet in one row. */
export function scannedId(test: ScannedTest, path: string, namespaceHint = ''): string {
  if (test.framework === 'dotnet') return `${namespaceHint ? `${namespaceHint}.` : ''}${test.group}.${test.name}`
  if (test.framework === 'pytest') return test.group.endsWith('.py') ? `${path}::${test.name}` : `${path}::${test.group}::${test.name}`
  return `${path}::${test.group ? `${test.group} > ` : ''}${test.name}`
}

export function csharpNamespace(text: string): string {
  return text.match(/^\s*namespace\s+([\w.]+)/m)?.[1] ?? ''
}

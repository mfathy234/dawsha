import type { TestCoverageLine } from './testingIpc'

export type CoverageMap = Map<string, Map<number, TestCoverageLine>>

const norm = (path: string): string => path.replace(/\\/g, '/').replace(/^\.\//, '')

function put(map: CoverageMap, file: string, line: number, hits: number, partial: boolean): void {
  const key = norm(file)
  const lines = map.get(key) ?? new Map<number, TestCoverageLine>()
  const known = lines.get(line)
  lines.set(line, { line, hits: (known?.hits ?? 0) + hits, ...(partial || known?.partial ? { partial: true } : {}) })
  map.set(key, lines)
}

/** Cobertura (coverlet): `<class filename>` with `<line number hits condition-coverage>`. */
export function parseCobertura(xml: string): CoverageMap {
  const map: CoverageMap = new Map()
  const sources = [...xml.matchAll(/<source>([^<]*)<\/source>/g)].map((m) => norm(m[1]).replace(/\/$/, ''))
  for (const klass of xml.matchAll(/<class\b([^>]*?)>([\s\S]*?)<\/class>/g)) {
    const filename = klass[1].match(/\bfilename="([^"]*)"/)?.[1]
    if (!filename) continue
    const abs = /^([A-Za-z]:)?[\\/]/.test(filename) || !sources.length ? filename : `${sources[0]}/${filename}`
    for (const line of klass[2].matchAll(/<line\b([^>]*?)\/?>/g)) {
      const number = Number(line[1].match(/\bnumber="(\d+)"/)?.[1])
      const hits = Number(line[1].match(/\bhits="(\d+)"/)?.[1] ?? 0)
      if (!Number.isFinite(number)) continue
      const branch = line[1].match(/condition-coverage="(\d+)%/)?.[1]
      put(map, abs, number, hits, hits > 0 && branch !== undefined && Number(branch) < 100)
    }
  }
  return map
}

export function parseLcov(text: string): CoverageMap {
  const map: CoverageMap = new Map()
  let file = ''
  const missed = new Set<number>()
  const lines: Array<[number, number]> = []
  const flush = (): void => {
    for (const [line, hits] of lines) put(map, file, line, hits, hits > 0 && missed.has(line))
    lines.length = 0
    missed.clear()
  }
  for (const raw of text.split(/\r?\n/)) {
    if (raw.startsWith('SF:')) file = raw.slice(3).trim()
    else if (raw.startsWith('DA:')) {
      const [line, hits] = raw.slice(3).split(',')
      lines.push([Number(line), Number(hits)])
    } else if (raw.startsWith('BRDA:')) {
      const [line, , , taken] = raw.slice(5).split(',')
      if (taken === '-' || Number(taken) === 0) missed.add(Number(line))
    } else if (raw === 'end_of_record') {
      if (file) flush()
      file = ''
    }
  }
  return map
}

/** Looks a project-relative path up in a map whose keys may be absolute or relative to another root. */
export function coverageFor(map: CoverageMap, rel: string, folder: string): TestCoverageLine[] {
  const target = norm(rel).toLowerCase()
  const root = norm(folder).replace(/\/$/, '').toLowerCase()
  for (const [key, lines] of map) {
    const lower = key.toLowerCase()
    if (lower === target || lower === `${root}/${target}` || lower.endsWith(`/${target}`) || target.endsWith(`/${lower}`)) return [...lines.values()].sort((a, b) => a.line - b.line)
  }
  return []
}

export function mergeCoverage(into: CoverageMap, from: CoverageMap): CoverageMap {
  for (const [file, lines] of from) for (const row of lines.values()) put(into, file, row.line, row.hits, row.partial === true)
  return into
}

export function coveredPercent(lines: readonly TestCoverageLine[]): number {
  return lines.length ? Math.round((lines.filter((row) => row.hits > 0).length / lines.length) * 100) : 0
}

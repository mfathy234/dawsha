// Reads a Markdown or plain-text plan into sections. Everything here is text: nothing is executed.
export type SectionKind = 'work' | 'tests' | 'paths' | 'constraints'

export interface PlanItem {
  lines: string[]
  tests: string[]
  paths: string[]
  done: boolean
}

export interface Section {
  heading: string
  level: number
  kind: SectionKind
  /** Heading sections from the document root down to this one. */
  trail: Section[]
  prose: string[]
  items: PlanItem[]
}

const LIST = /^(\s*)((?:[-*+•‣◦▪●]|\d+[.)])\s+)(.*)$/
const FENCE = /^(\x60{3}|~~~)/
const HEADINGS: [SectionKind, RegExp][] = [
  ['tests', /^(acceptance( (criteria|tests?|checks?))?|success criteria|definition of done|done when|verification|exit criteria)$/i],
  ['paths', /^(files|owned files|files to (change|touch|edit)|paths|file scope)$/i],
  ['constraints', /^(what counts as success|success metrics|out of scope|not in scope|non[- ]goals?|constraints|guardrails)$/i]
]
const ROW = /^\|.*\|$/
const DIVIDER = /^\|?\s*:?-{3,}:?\s*(?:\|\s*:?-{3,}:?\s*)*\|?$/
const LABEL = /^(?:\*\*|__)?(acceptance(?: criteria| tests?| checks?)?|done when|verify|tests?|files|owned files|paths)\s*(?:\*\*|__)?:(?:\*\*|__)?\s*(.*)$/i

const headingText = (text: string) => text.replace(/\s+#+$/, '').replace(/\*\*|__/g, '').trim()
const kindOf = (heading: string) => {
  const name = heading.replace(/^\d+(?:\.\d+)*[.)]?\s+/, '').replace(/\s*:$/, '')
  return HEADINGS.find(([, pattern]) => pattern.test(name))?.[0]
}
const labelKind = (name: string): SectionKind => /files|paths/i.test(name) ? 'paths' : 'tests'
const cells = (row: string) => row.slice(1, -1).split(/(?<!\\)\|/).map(cell => cell.replace(/\\\|/g, '|').trim())
const unbox = (text: string) => text.replace(/^\[[ xX]\]\s*/, '')
const plainLine = (line: string) => unbox(line.trim().replace(LIST, '$3')).trim()

export function readSections(source: string): { sections: Section[]; questions: string[] } {
  const text = source.replace(/\r\n?/g, '\n')
    .replace(/^---\n[\s\S]*?\n---(?:\n|$)/, '')
    .replace(/<!--[\s\S]*?-->/g, '')
  const root: Section = { heading: '', level: 0, kind: 'work', trail: [], prose: [], items: [] }
  const sections = [root]
  const questions: string[] = []
  let headings: Section[] = []
  let section = root
  let item: PlanItem | undefined
  let indent = 0
  let column = 0
  let mode: SectionKind = 'work'
  let fenced = false
  let blank = false

  const open = (heading: string, level: number, kind: SectionKind, parents: Section[]) => {
    const next: Section = { heading, level, kind, trail: [], prose: [], items: [] }
    next.trail = [...parents, next]
    sections.push(next)
    section = next
    item = undefined
    return next
  }
  const addToItem = (target: PlanItem, raw: string) => {
    const line = raw.slice(Math.min(column, raw.length - raw.trimStart().length))
    const label = fenced ? null : LABEL.exec(plainLine(line))
    if (label) {
      mode = labelKind(label[1])
      if (label[2]) (mode === 'paths' ? target.paths : target.tests).push(label[2])
    } else if (mode === 'work' || fenced) {
      if (blank) target.lines.push('')
      target.lines.push(line.trimEnd())
    } else (mode === 'paths' ? target.paths : target.tests).push(plainLine(line))
  }

  let table: string[] | undefined
  const rows = text.split('\n')
  for (const [at, raw] of rows.entries()) {
    const line = raw.replace(/^\s*>\s?/, '').replace(/\t/g, '    ')
    const trimmed = line.trim()
    const depth = line.length - line.trimStart().length
    if (FENCE.test(trimmed)) {
      if (item && depth > indent) addToItem(item, line)
      fenced = !fenced
      continue
    }
    if (fenced) {
      if (item && (depth > indent || !trimmed)) addToItem(item, line)
      continue
    }
    if (table && ROW.test(trimmed)) {
      const row = cells(trimmed)
      if (!DIVIDER.test(trimmed) && row[0]) {
        const rest = row.flatMap((cell, i) => i && cell ? [(table![i] ? table![i] + ': ' : '') + cell] : [])
        item = undefined
        section.items.push({ lines: [row[0], ...rest], tests: [], paths: [], done: false })
      }
      blank = false
      continue
    }
    table = undefined
    if (!item && ROW.test(trimmed) && DIVIDER.test(rows[at + 1]?.trim() ?? '')) {
      table = cells(trimmed)
      blank = false
      continue
    }
    if (!trimmed) {
      blank = true
      if (!item) section.prose.push('')
      continue
    }
    if (/^([-*_])(\s*\1){2,}$/.test(trimmed)) { item = undefined; continue }
    const heading = /^(#{1,6})\s+(.+)$/.exec(trimmed)
    const list = LIST.exec(line)
    const nested = !!item && depth > indent
    if (heading && !nested) {
      const level = heading[1].length
      headings = headings.filter(parent => parent.level < level)
      const title = headingText(heading[2])
      const kind = kindOf(title) ?? headings.at(-1)?.kind ?? 'work'
      headings.push(open(title, level, kind, headings))
    } else if (nested) {
      addToItem(item!, line)
    } else if (list) {
      item = { lines: [unbox(list[3]).trim()], tests: [], paths: [], done: /^\[[xX]\]/.test(list[3]) }
      indent = depth
      column = depth + list[2].length
      mode = 'work'
      section.items.push(item)
    } else if (LABEL.test(trimmed)) {
      const [, name, rest] = LABEL.exec(trimmed)!
      const next = open(headingText(name), 7, labelKind(name), headings)
      if (rest) next.prose.push(rest)
    } else if (trimmed.endsWith('?')) {
      item = undefined
      questions.push(trimmed)
    } else if (item && !blank) {
      addToItem(item, line)
    } else {
      // Prose after an inline "Acceptance:" list belongs to the heading again.
      if (section.level === 7) section = headings.at(-1) ?? root
      item = undefined
      section.prose.push(trimmed)
    }
    blank = false
  }
  return { sections, questions }
}

export const proseText = (lines: string[]) => lines.join('\n').replace(/\n{3,}/g, '\n\n').trim()

/** Every written line of a criteria, files or constraints section, without list markers. */
export function sectionLines(section: Section): string[] {
  return [...section.prose, ...section.items.flatMap(i => [...i.lines, ...i.tests, ...i.paths])]
    .map(plainLine).filter(Boolean)
}

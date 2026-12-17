import { encodeText, toB64, toB64u, toHex } from './cryptoTool'
import { relativeTime } from './jwt'
import { diffLines, splitLines } from './lineDiff'

/* ---------- Regex Tester ---------- */

export const REGEX_MAX_MATCHES = 500
export const REGEX_ALLOWED_FLAGS = ['g', 'i', 'm', 's', 'u'] as const
export type RegexFlag = (typeof REGEX_ALLOWED_FLAGS)[number]

export interface RegexPreset {
  id: string
  label: string
  pattern: string
  flags: string
  sample: string
}

export const REGEX_PRESETS: readonly RegexPreset[] = [
  {
    id: 'email',
    label: 'Email',
    pattern: '(?<user>[a-zA-Z0-9._%+-]+)@(?<domain>[a-zA-Z0-9.-]+\\.[a-zA-Z]{2,})',
    flags: 'g',
    sample: 'Contact support@dawsha.dev or alice.chen+dev@example.co.uk for access.'
  },
  {
    id: 'uuid',
    label: 'UUID',
    pattern: '\\b[0-9a-f]{8}-[0-9a-f]{4}-[1-5][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\\b',
    flags: 'gi',
    sample: 'Request 550e8400-e29b-41d4-a716-446655440000 matched session 123e4567-e89b-12d3-a456-426614174000.'
  },
  {
    id: 'url',
    label: 'URL',
    pattern: 'https?:\\/\\/(?<host>[^\\s/:?#]+)(?::(?<port>\\d+))?(?<path>\\/[^\\s?#]*)?(?:\\?(?<query>[^\\s#]*))?',
    flags: 'g',
    sample: 'Fetch https://api.example.com:8443/v2/users?active=true or http://localhost:3000/health'
  },
  {
    id: 'ipv4',
    label: 'IPv4',
    pattern: '\\b(?:25[0-5]|2[0-4]\\d|1\\d\\d|[1-9]?\\d)(?:\\.(?:25[0-5]|2[0-4]\\d|1\\d\\d|[1-9]?\\d)){3}\\b',
    flags: 'g',
    sample: 'Allowed: 192.168.1.10, 10.0.0.1, 127.0.0.1. Invalid: 999.10.0.1.'
  },
  {
    id: 'semver',
    label: 'Semver',
    pattern: 'v?(?<major>0|[1-9]\\d*)\\.(?<minor>0|[1-9]\\d*)\\.(?<patch>0|[1-9]\\d*)(?:-(?<prerelease>[0-9A-Za-z.-]+))?',
    flags: 'g',
    sample: 'Upgraded from 1.16.3 to v1.16.4-rc.1 (next: 2.0.0).'
  },
  {
    id: 'iso-date',
    label: 'ISO Date',
    pattern: '(?<year>\\d{4})-(?<month>0[1-9]|1[0-2])-(?<day>0[1-9]|[12]\\d|3[01])(?:T(?<time>\\d{2}:\\d{2}:\\d{2}(?:\\.\\d+)?)(?:Z|[+-]\\d{2}:\\d{2})?)?',
    flags: 'g',
    sample: 'Deploy window: 2026-12-17T16:43:05Z until 2026-12-18.'
  }
]

export interface RegexMatch {
  index: number
  start: number
  end: number
  match: string
  groups: Array<string | undefined>
  namedGroups: Record<string, string | undefined>
}

export type RegexEvalResult =
  | {
      ok: true
      pattern: string
      flags: string
      matches: RegexMatch[]
      truncated: boolean
      replaced?: string
    }
  | { ok: false; error: string }

function normalizeFlags(flags: string): string {
  const seen = new Set<string>()
  let out = ''
  for (const ch of flags) {
    if (!seen.has(ch)) {
      seen.add(ch)
      out += ch
    }
  }
  return out
}

export function evaluateRegex(
  pattern: string,
  flags: string,
  input: string,
  replacement?: string
): RegexEvalResult {
  const cleanFlags = normalizeFlags(flags)
  let re: RegExp
  try {
    re = new RegExp(pattern, cleanFlags)
  } catch (error) {
    return { ok: false, error: error instanceof Error ? error.message : 'Invalid regular expression.' }
  }

  if (pattern === '') {
    return {
      ok: true,
      pattern,
      flags: cleanFlags,
      matches: [],
      truncated: false,
      ...(replacement !== undefined ? { replaced: input } : {})
    }
  }

  const matches: RegexMatch[] = []
  let truncated = false

  if (!re.global) {
    const m = re.exec(input)
    if (m) {
      matches.push({
        index: 0,
        start: m.index,
        end: m.index + m[0].length,
        match: m[0],
        groups: m.slice(1),
        namedGroups: m.groups ? { ...m.groups } : {}
      })
    }
  } else {
    while (matches.length < REGEX_MAX_MATCHES) {
      const m = re.exec(input)
      if (!m) break
      matches.push({
        index: matches.length,
        start: m.index,
        end: m.index + m[0].length,
        match: m[0],
        groups: m.slice(1),
        namedGroups: m.groups ? { ...m.groups } : {}
      })
      if (m[0].length === 0) {
        if (re.lastIndex >= input.length) break
        const cp = input.codePointAt(re.lastIndex) ?? 0
        re.lastIndex += (re.unicode || re.unicodeSets) && cp > 0xffff ? 2 : 1
      }
    }
    if (matches.length === REGEX_MAX_MATCHES && re.lastIndex <= input.length) {
      truncated = re.exec(input) !== null
    }
  }

  let replaced: string | undefined
  if (replacement !== undefined) {
    replaced = input.replace(new RegExp(pattern, cleanFlags), replacement)
  }

  return {
    ok: true,
    pattern,
    flags: cleanFlags,
    matches,
    truncated,
    ...(replacement !== undefined ? { replaced } : {})
  }
}

/* ---------- Text Diff ---------- */

export interface TextDiffOptions {
  ignoreWhitespace?: boolean
  ignoreCase?: boolean
}

export interface TextDiffLine {
  type: 'same' | 'del' | 'add'
  line: string
  leftNumber: number | null
  rightNumber: number | null
}

export interface TextDiffHunk {
  leftStart: number
  leftCount: number
  rightStart: number
  rightCount: number
  lines: TextDiffLine[]
}

export interface TextDiffResult {
  lines: TextDiffLine[]
  hunks: TextDiffHunk[]
  added: number
  removed: number
  unchanged: number
}

function normalizeDiffLine(line: string, options: TextDiffOptions): string {
  let out = line
  if (options.ignoreWhitespace) out = out.trim().replace(/\s+/g, ' ')
  if (options.ignoreCase) out = out.toLowerCase()
  return out
}

const HUNK_CONTEXT = 3

function buildDiffHunks(lines: readonly TextDiffLine[]): TextDiffHunk[] {
  const changeIndices: number[] = []
  for (let i = 0; i < lines.length; i++) {
    if (lines[i].type !== 'same') changeIndices.push(i)
  }
  if (changeIndices.length === 0) return []

  const ranges: Array<[number, number]> = []
  for (const idx of changeIndices) {
    const start = Math.max(0, idx - HUNK_CONTEXT)
    const end = Math.min(lines.length - 1, idx + HUNK_CONTEXT)
    const last = ranges[ranges.length - 1]
    if (last && start <= last[1] + 1) last[1] = end
    else ranges.push([start, end])
  }

  return ranges.map(([start, end]) => {
    const slice = lines.slice(start, end + 1)
    let leftStart = 0
    let rightStart = 0
    let leftCount = 0
    let rightCount = 0
    for (const item of slice) {
      if (item.leftNumber !== null) {
        if (leftStart === 0) leftStart = item.leftNumber
        leftCount++
      }
      if (item.rightNumber !== null) {
        if (rightStart === 0) rightStart = item.rightNumber
        rightCount++
      }
    }
    return { leftStart, leftCount, rightStart, rightCount, lines: slice }
  })
}

export function computeTextDiff(
  left: string,
  right: string,
  options: TextDiffOptions = {}
): TextDiffResult {
  const rawLeft = left === '' ? [] : splitLines(left)
  const rawRight = right === '' ? [] : splitLines(right)
  const normLeft = rawLeft.map((line) => normalizeDiffLine(line, options))
  const normRight = rawRight.map((line) => normalizeDiffLine(line, options))

  const ops = diffLines(normLeft, normRight)
  const lines: TextDiffLine[] = []
  let leftIdx = 0
  let rightIdx = 0
  let added = 0
  let removed = 0
  let unchanged = 0

  for (const op of ops) {
    if (op.type === 'same') {
      lines.push({
        type: 'same',
        line: rawRight[rightIdx],
        leftNumber: leftIdx + 1,
        rightNumber: rightIdx + 1
      })
      leftIdx++
      rightIdx++
      unchanged++
    } else if (op.type === 'del') {
      lines.push({
        type: 'del',
        line: rawLeft[leftIdx],
        leftNumber: leftIdx + 1,
        rightNumber: null
      })
      leftIdx++
      removed++
    } else {
      lines.push({
        type: 'add',
        line: rawRight[rightIdx],
        leftNumber: null,
        rightNumber: rightIdx + 1
      })
      rightIdx++
      added++
    }
  }

  return {
    lines,
    hunks: buildDiffHunks(lines),
    added,
    removed,
    unchanged
  }
}

/* ---------- Dev Converter: Timestamps ---------- */

export type TimestampSourceKind = 'seconds' | 'milliseconds' | 'date' | 'now'

export type TimestampResult =
  | {
      ok: true
      ms: number
      seconds: number
      iso: string
      utc: string
      local: string
      relative: string
      detected: TimestampSourceKind
    }
  | { ok: false; error: string }

const MAX_DATE_MS = 8.64e15

export function parseTimestamp(input: string, nowMs: number = Date.now()): TimestampResult {
  const trimmed = input.trim()
  if (!trimmed) return { ok: false, error: 'Enter a Unix timestamp (seconds or ms) or a date string.' }

  let ms: number
  let detected: TimestampSourceKind

  if (trimmed.toLowerCase() === 'now') {
    ms = nowMs
    detected = 'now'
  } else if (/^-?\d+(?:\.\d+)?$/.test(trimmed)) {
    const num = Number(trimmed)
    if (!Number.isFinite(num)) return { ok: false, error: 'Timestamp number is out of range.' }
    if (Math.abs(num) >= 1e11) {
      ms = Math.trunc(num)
      detected = 'milliseconds'
    } else {
      ms = Math.round(num * 1000)
      detected = 'seconds'
    }
  } else {
    const parsed = Date.parse(trimmed)
    if (Number.isNaN(parsed)) {
      return { ok: false, error: 'Could not parse this timestamp or date string.' }
    }
    ms = parsed
    detected = 'date'
  }

  if (!Number.isFinite(ms) || Math.abs(ms) > MAX_DATE_MS) {
    return { ok: false, error: 'Date is outside the valid JavaScript Date range.' }
  }

  const date = new Date(ms)
  return {
    ok: true,
    ms,
    seconds: Math.floor(ms / 1000),
    iso: date.toISOString(),
    utc: date.toUTCString(),
    local: date.toLocaleString(),
    relative: relativeTime(ms / 1000, nowMs),
    detected
  }
}

/* ---------- Dev Converter: Cron ---------- */

export interface CronRun {
  iso: string
  utc: string
  local: string
  ms: number
}

export type CronResult =
  | {
      ok: true
      expression: string
      description: string
      runs: CronRun[]
    }
  | { ok: false; error: string }

const MONTH_NAMES: Record<string, number> = {
  jan: 1, feb: 2, mar: 3, apr: 4, may: 5, jun: 6,
  jul: 7, aug: 8, sep: 9, oct: 10, nov: 11, dec: 12
}
const MONTH_LABELS = ['', 'Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']
const DOW_NAMES: Record<string, number> = {
  sun: 0, mon: 1, tue: 2, wed: 3, thu: 4, fri: 5, sat: 6
}
const DOW_LABELS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat']
const MAX_MONTH_DAYS = [0, 31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]

function parseCronToken(token: string, min: number, max: number, aliases?: Record<string, number>): number | null {
  const lower = token.toLowerCase()
  if (aliases && lower in aliases) return aliases[lower]
  if (!/^\d+$/.test(token)) return null
  const num = Number(token)
  if (!Number.isInteger(num) || num < min || num > max) return null
  return num
}

function parseCronField(
  raw: string,
  label: string,
  min: number,
  max: number,
  aliases?: Record<string, number>,
  normalize?: (value: number) => number
): Set<number> | string {
  const parts = raw.split(',')
  const values = new Set<number>()
  for (const part of parts) {
    if (!part) return `Empty item in ${label} field.`
    const slashParts = part.split('/')
    if (slashParts.length > 2) return `Invalid step syntax "${part}" in ${label} field.`
    const [base, stepStr] = slashParts
    let step = 1
    if (stepStr !== undefined) {
      if (!/^\d+$/.test(stepStr)) return `Invalid step "${stepStr}" in ${label} field.`
      step = Number(stepStr)
      if (step < 1) return `Step must be at least 1 in ${label} field.`
    }

    if (base === '*') {
      for (let v = min; v <= max; v += step) values.add(normalize ? normalize(v) : v)
    } else if (base.includes('-')) {
      const rangeParts = base.split('-')
      if (rangeParts.length !== 2) return `Invalid range "${base}" in ${label} field.`
      const start = parseCronToken(rangeParts[0], min, max, aliases)
      const end = parseCronToken(rangeParts[1], min, max, aliases)
      if (start === null || end === null || start > end) {
        return `Invalid range "${base}" in ${label} field (expected ${min}-${max}).`
      }
      for (let v = start; v <= end; v += step) values.add(normalize ? normalize(v) : v)
    } else {
      const single = parseCronToken(base, min, max, aliases)
      if (single === null) return `Invalid value "${base}" in ${label} field (expected ${min}-${max}).`
      if (stepStr !== undefined) {
        for (let v = single; v <= max; v += step) values.add(normalize ? normalize(v) : v)
      } else {
        values.add(normalize ? normalize(single) : single)
      }
    }
  }
  return values
}

function formatValues(values: Set<number>, format: (n: number) => string): string {
  return [...values].sort((a, b) => a - b).map(format).join(', ')
}

function buildCronDescription(
  fields: readonly string[],
  minutes: Set<number>,
  hours: Set<number>,
  doms: Set<number>,
  months: Set<number>,
  dows: Set<number>
): string {
  const [fMin, fHour, fDom, fMon, fDow] = fields
  const pad2 = (n: number): string => String(n).padStart(2, '0')

  if (fMin === '*' && fHour === '*' && fDom === '*' && fMon === '*' && fDow === '*') {
    return 'Every minute (UTC)'
  }
  if (/^\*\/\d+$/.test(fMin) && fHour === '*' && fDom === '*' && fMon === '*' && fDow === '*') {
    return `Every ${fMin.slice(2)} minutes (UTC)`
  }
  if (minutes.size === 1 && fHour === '*' && fDom === '*' && fMon === '*' && fDow === '*') {
    return `Every hour at minute ${pad2([...minutes][0])} (UTC)`
  }
  if (minutes.size === 1 && /^\*\/\d+$/.test(fHour) && fDom === '*' && fMon === '*' && fDow === '*') {
    return `Every ${fHour.slice(2)} hours at minute ${pad2([...minutes][0])} (UTC)`
  }
  if (minutes.size === 1 && hours.size === 1 && fDom === '*' && fMon === '*' && fDow === '*') {
    return `Every day at ${pad2([...hours][0])}:${pad2([...minutes][0])} UTC`
  }

  const parts: string[] = []
  if (fMin === '*') parts.push('every minute')
  else if (/^\*\/\d+$/.test(fMin)) parts.push(`every ${fMin.slice(2)} minutes`)
  else if (minutes.size === 1 && hours.size === 1) parts.push(`at ${pad2([...hours][0])}:${pad2([...minutes][0])} UTC`)
  else parts.push(`at minute ${formatValues(minutes, pad2)}`)

  if (!(minutes.size === 1 && hours.size === 1)) {
    if (fHour === '*') parts.push('of every hour')
    else if (/^\*\/\d+$/.test(fHour)) parts.push(`every ${fHour.slice(2)} hours`)
    else parts.push(`past hour ${formatValues(hours, pad2)} UTC`)
  }

  if (fDom !== '*' && fDow !== '*') {
    parts.push(`on day ${formatValues(doms, String)} or ${formatValues(dows, (d) => DOW_LABELS[d])}`)
  } else {
    if (fDom !== '*') parts.push(`on day ${formatValues(doms, String)} of the month`)
    if (fDow !== '*') parts.push(`on ${formatValues(dows, (d) => DOW_LABELS[d])}`)
  }

  if (fMon !== '*') parts.push(`in ${formatValues(months, (m) => MONTH_LABELS[m])}`)

  const text = parts.join(', ')
  return text.charAt(0).toUpperCase() + text.slice(1)
}

export function describeCron(
  expr: string,
  fromDate: Date = new Date(),
  count = 5
): CronResult {
  const clean = expr.trim().replace(/\s+/g, ' ')
  if (!clean) return { ok: false, error: 'Enter a 5-field cron expression (min hour day month weekday).' }
  const fields = clean.split(' ')
  if (fields.length !== 5) {
    return { ok: false, error: `Expected 5 cron fields (min hour dom month dow), got ${fields.length}.` }
  }

  const minutes = parseCronField(fields[0], 'minute', 0, 59)
  if (typeof minutes === 'string') return { ok: false, error: minutes }
  const hours = parseCronField(fields[1], 'hour', 0, 23)
  if (typeof hours === 'string') return { ok: false, error: hours }
  const doms = parseCronField(fields[2], 'day-of-month', 1, 31)
  if (typeof doms === 'string') return { ok: false, error: doms }
  const months = parseCronField(fields[3], 'month', 1, 12, MONTH_NAMES)
  if (typeof months === 'string') return { ok: false, error: months }
  const dows = parseCronField(fields[4], 'day-of-week', 0, 7, DOW_NAMES, (v) => (v === 7 ? 0 : v))
  if (typeof dows === 'string') return { ok: false, error: dows }

  const domWild = fields[2] === '*'
  const dowWild = fields[4] === '*'

  // Reject impossible calendar combinations like Feb 30/31 or Apr 31 when weekday isn't an alternate trigger.
  if (dowWild) {
    let anyValidDay = false
    for (const m of months) {
      const maxD = MAX_MONTH_DAYS[m]
      for (const d of doms) {
        if (d <= maxD) {
          anyValidDay = true
          break
        }
      }
      if (anyValidDay) break
    }
    if (!anyValidDay) {
      return { ok: false, error: 'This cron schedule never matches a valid calendar date.' }
    }
  }

  const targetCount = Math.max(0, Math.min(50, Math.trunc(count)))
  const runs: CronRun[] = []

  if (targetCount > 0) {
    const startMs = Math.floor(fromDate.getTime() / 60_000) * 60_000 + 60_000
    if (!Number.isFinite(startMs)) return { ok: false, error: 'Invalid start date.' }

    let cursorMs = startMs
    const maxYear = new Date(startMs).getUTCFullYear() + 28
    let iterations = 0
    const MAX_ITERATIONS = 50_000

    while (runs.length < targetCount && iterations < MAX_ITERATIONS) {
      iterations++
      const d = new Date(cursorMs)
      const year = d.getUTCFullYear()
      if (year > maxYear) break

      const month = d.getUTCMonth() + 1
      if (!months.has(month)) {
        cursorMs = Date.UTC(year, month, 1, 0, 0, 0)
        continue
      }

      const day = d.getUTCDate()
      const dow = d.getUTCDay()
      const dayMatches = !domWild && !dowWild
        ? doms.has(day) || dows.has(dow)
        : doms.has(day) && dows.has(dow)
      if (!dayMatches) {
        cursorMs = Date.UTC(year, month - 1, day + 1, 0, 0, 0)
        continue
      }

      const hour = d.getUTCHours()
      if (!hours.has(hour)) {
        cursorMs = Date.UTC(year, month - 1, day, hour + 1, 0, 0)
        continue
      }

      const minute = d.getUTCMinutes()
      if (!minutes.has(minute)) {
        cursorMs += 60_000
        continue
      }

      runs.push({
        ms: cursorMs,
        iso: d.toISOString(),
        utc: d.toUTCString(),
        local: d.toLocaleString()
      })
      cursorMs += 60_000
    }

    if (runs.length === 0) {
      return { ok: false, error: 'No matching run dates found within the next 28 years.' }
    }
  }

  return {
    ok: true,
    expression: clean,
    description: buildCronDescription(fields, minutes, hours, doms, months, dows),
    runs
  }
}

/* ---------- Dev Converter: Encodings ---------- */

export type EncodingMode = 'base64' | 'base64url' | 'url' | 'hex'
export type EncodingDirection = 'encode' | 'decode'
export type EncodingResult = { ok: true; output: string } | { ok: false; error: string }

function decodeUtf8Strict(bytes: Uint8Array): string | null {
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes)
  } catch {
    return null
  }
}

function decodeBase64Bytes(input: string, urlSafe: boolean): Uint8Array | string {
  const stripped = input.replace(/\s+/g, '')
  const pattern = urlSafe ? /^[A-Za-z0-9_-]*={0,2}$/ : /^[A-Za-z0-9+/]*={0,2}$/
  if (!pattern.test(stripped)) {
    return urlSafe
      ? 'Invalid Base64URL characters. Expected A-Z, a-z, 0-9, -, _ and optional = padding.'
      : 'Invalid Base64 characters. Expected A-Z, a-z, 0-9, +, / and optional = padding.'
  }
  const noPad = stripped.replace(/=+$/, '')
  if (noPad.length % 4 === 1) return 'Invalid Base64 length.'
  const std = (urlSafe ? noPad.replaceAll('-', '+').replaceAll('_', '/') : noPad)
    .padEnd(Math.ceil(noPad.length / 4) * 4, '=')
  try {
    const bin = atob(std)
    const bytes = new Uint8Array(bin.length)
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i)
    return bytes
  } catch {
    return urlSafe ? 'Invalid Base64URL input.' : 'Invalid Base64 input.'
  }
}

export function convertEncoding(
  mode: EncodingMode,
  direction: EncodingDirection,
  input: string
): EncodingResult {
  if (input === '') return { ok: true, output: '' }

  if (direction === 'encode') {
    const bytes = encodeText(input)
    switch (mode) {
      case 'base64':
        return { ok: true, output: toB64(bytes) }
      case 'base64url':
        return { ok: true, output: toB64u(bytes).replace(/=+$/, '') }
      case 'hex':
        return { ok: true, output: toHex(bytes) }
      case 'url':
        return { ok: true, output: encodeURIComponent(input) }
    }
  }

  switch (mode) {
    case 'base64':
    case 'base64url': {
      const bytes = decodeBase64Bytes(input, mode === 'base64url')
      if (typeof bytes === 'string') return { ok: false, error: bytes }
      const text = decodeUtf8Strict(bytes)
      return text === null
        ? { ok: false, error: 'Decoded bytes are not valid UTF-8 text.' }
        : { ok: true, output: text }
    }
    case 'hex': {
      const clean = input.replace(/\s+/g, '')
      if (!/^[0-9a-fA-F]*$/.test(clean)) {
        return { ok: false, error: 'Invalid hex characters. Use pairs of 0-9 and a-f.' }
      }
      if (clean.length % 2 !== 0) {
        return { ok: false, error: 'Hex input must have an even number of characters.' }
      }
      const bytes = Uint8Array.from(clean.match(/../g) ?? [], (pair) => parseInt(pair, 16))
      const text = decodeUtf8Strict(bytes)
      return text === null
        ? { ok: false, error: 'Decoded bytes are not valid UTF-8 text.' }
        : { ok: true, output: text }
    }
    case 'url': {
      try {
        return { ok: true, output: decodeURIComponent(input) }
      } catch {
        return { ok: false, error: 'Invalid URL-encoded string (malformed % escape).' }
      }
    }
  }
}

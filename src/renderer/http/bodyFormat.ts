export type BodyKind = 'json' | 'xml' | 'html' | 'javascript' | 'graphql' | 'text'

const FORMAT_LIMIT = 2_000_000
const VOID = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'param', 'source', 'track', 'wbr', '!doctype'])

export function kindOfContentType(contentType: string, text = ''): BodyKind {
  const type = contentType.toLowerCase()
  if (type.includes('json') || type.includes('+json')) return 'json'
  if (type.includes('html')) return 'html'
  if (type.includes('xml')) return 'xml'
  if (type.includes('javascript') || type.includes('ecmascript')) return 'javascript'
  if (type.includes('graphql')) return 'graphql'
  if (type === '' || type.startsWith('text/plain') || type.includes('octet-stream')) {
    const head = text.trimStart().slice(0, 1)
    if (head === '{' || head === '[') return jsonProblem(text) === null ? 'json' : 'text'
    if (head === '<') return /^<!doctype html|^<html/i.test(text.trimStart()) ? 'html' : 'xml'
  }
  return 'text'
}

export function contentLabel(contentType: string): string {
  const media = contentType.split(';')[0].trim().toLowerCase()
  return media === '' ? 'no content type' : media
}

export interface JsonProblem {
  message: string
  from: number
}

export function jsonProblem(text: string): JsonProblem | null {
  if (text.trim() === '') return null
  try {
    JSON.parse(text)
    return null
  } catch (error) {
    const message = error instanceof Error ? error.message : 'Invalid JSON'
    const position = /position (\d+)/.exec(message)
    if (position) return { message, from: Math.min(Number(position[1]), text.length) }
    const lineColumn = /line (\d+) column (\d+)/.exec(message)
    if (lineColumn) {
      const lines = text.split('\n')
      const line = Math.min(Number(lineColumn[1]), lines.length)
      const before = lines.slice(0, line - 1).reduce((sum, row) => sum + row.length + 1, 0)
      return { message, from: Math.min(before + Number(lineColumn[2]) - 1, text.length) }
    }
    return { message, from: 0 }
  }
}

export function formatJson(text: string): string | null {
  if (text.trim() === '' || text.length > FORMAT_LIMIT) return null
  try {
    return JSON.stringify(JSON.parse(text), null, 2)
  } catch {
    return null
  }
}

const TOKEN = /<!--[\s\S]*?-->|<!\[CDATA\[[\s\S]*?\]\]>|<[^>]+>|[^<]+/g

function tagName(tag: string): string {
  return /^<\/?\s*([^\s/>]+)/.exec(tag)?.[1]?.toLowerCase() ?? ''
}

export function formatMarkup(text: string, html: boolean): string | null {
  if (text.trim() === '' || text.length > FORMAT_LIMIT) return null
  const tokens = (text.match(TOKEN) ?? []).map((token) => (token.startsWith('<') ? token : token.replace(/\s+/g, ' ').trim())).filter((token) => token !== '')
  const lines: string[] = []
  let depth = 0
  const pad = (): string => '  '.repeat(Math.max(0, depth))
  for (let index = 0; index < tokens.length; index += 1) {
    const token = tokens[index]
    if (!token.startsWith('<') || token.startsWith('<!') || token.startsWith('<?') || token.endsWith('/>')) {
      lines.push(pad() + token)
      continue
    }
    const name = tagName(token)
    if (token.startsWith('</')) {
      depth -= 1
      lines.push(pad() + token)
      continue
    }
    if (html && VOID.has(name)) {
      lines.push(pad() + token)
      continue
    }
    const next = tokens[index + 1]
    const close = tokens[index + 2]
    if (next !== undefined && !next.startsWith('<') && close !== undefined && close.startsWith('</') && tagName(close) === name) {
      lines.push(`${pad()}${token}${next}${close}`)
      index += 2
      continue
    }
    lines.push(pad() + token)
    depth += 1
  }
  return lines.join('\n')
}

/** The pretty form of a body, or null when it cannot be formatted (not valid, too large, or a kind with no formatter). */
export function formatBody(text: string, kind: BodyKind): string | null {
  if (kind === 'json') return formatJson(text)
  if (kind === 'xml') return formatMarkup(text, false)
  if (kind === 'html') return formatMarkup(text, true)
  return null
}

export const extensionOf = (kind: BodyKind): string => ({ json: 'json', xml: 'xml', html: 'html', javascript: 'js', graphql: 'graphql', text: 'txt' })[kind]

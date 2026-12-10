import { method, moveSecret, newRequest, pair, sanitizeRequest } from './formatHelpers'
import type { HttpRequest } from './types'

/** Shell tokenizer only: never evaluates substitutions, redirects or commands. */
export function curlWords(text: string): string[] {
  const words: string[] = []
  let word = '', quote = '', started = false
  for (let i = 0; i < text.length; i++) {
    const char = text[i]
    if (char === '\\' && quote !== "'") {
      const next = text[++i]
      if (next === undefined) throw new Error('Incomplete curl escape')
      if (next === '\n') continue
      if (next === '\r' && text[i + 1] === '\n') { i++; continue }
      if (quote === '"' && !['$', '`', '"', '\\'].includes(next)) word += '\\'
      word += next; started = true
    } else if (quote) {
      if (char === quote) quote = ''
      else word += char
    } else if (char === "'" || char === '"') { quote = char; started = true }
    else if (/\s/.test(char)) { if (started) { words.push(word); word = ''; started = false } }
    else { word += char; started = true }
  }
  if (quote) throw new Error('Unterminated quote in curl command')
  if (started) words.push(word)
  return words
}

function header(text: string): ReturnType<typeof pair> {
  const colon = text.indexOf(':')
  if (colon < 1) throw new Error(`Invalid curl header: ${text}`)
  return pair(text.slice(0, colon).trim(), text.slice(colon + 1).trim())
}

export function parseCurl(text: string, options: { allowFiles?: boolean } = {}): { request: HttpRequest; movedToken: boolean; secrets: Record<string, string> } {
  const words = curlWords(text.trim())
  if (!/^curl(?:\.exe)?$/i.test(words.shift() ?? '')) throw new Error('Expected a curl command')
  const allowFiles = options.allowFiles !== false
  const noFiles = (): never => { throw new Error('Curl commands from agents cannot read local files (@file)') }
  const request = newRequest('Imported curl')
  const secrets: Record<string, string> = {}
  let explicitMethod = false, queryData = false, digest = false
  const data: string[] = []
  for (let i = 0; i < words.length; i++) {
    const [option, inline] = words[i].startsWith('--') ? words[i].split(/=(.*)/s, 2) : [words[i], undefined]
    const value = (): string => { const result = inline ?? words[++i]; if (result === undefined) throw new Error(`Missing value for ${option}`); return result }
    if (['-X', '--request'].includes(option)) { request.method = method(value()); explicitMethod = true }
    else if (['-H', '--header'].includes(option)) request.headers.push(header(value()))
    else if (['-d', '--data', '--data-raw', '--data-binary', '--data-urlencode'].includes(option)) {
      const content = value()
      if (!allowFiles && option !== '--data-raw' && option !== '--data-urlencode' && content.startsWith('@')) noFiles()
      if (option !== '--data-raw' && option !== '--data-urlencode' && content.startsWith('@')) request.body = { type: 'binary', file: content.slice(1) }
      else data.push(option === '--data-urlencode' ? encodeData(content) : content)
    } else if (['-F', '--form', '--form-string'].includes(option)) {
      const content = value(), index = content.indexOf('=')
      if (index < 1) throw new Error('Curl form fields must use name=value')
      if (request.body.type !== 'form') request.body = { type: 'form', fields: [] }
      const field = content.slice(index + 1), file = option !== '--form-string' && field.startsWith('@')
      if (file && !allowFiles) noFiles()
      request.body.fields.push({ ...pair(content.slice(0, index), file ? field.slice(1).split(';')[0] : field), type: file ? 'file' : 'text' })
    } else if (['-u', '--user'].includes(option)) {
      const content = value(), index = content.indexOf(':')
      request.auth = { type: 'basic', username: index < 0 ? content : content.slice(0, index), password: index < 0 ? '' : content.slice(index + 1) }
    } else if (option === '--url') request.url = value()
    else if (option === '--digest') digest = true
    else if (['-I', '--head'].includes(option)) { request.method = 'HEAD'; explicitMethod = true }
    else if (['-G', '--get'].includes(option)) queryData = true
    else if (['-k', '--insecure'].includes(option)) request.settings.verifySsl = 'off'
    else if (['-L', '--location'].includes(option)) request.settings.followRedirects = true
    else if (['--max-time', '-m'].includes(option)) request.settings.timeoutMs = Number(value()) * 1000
    else if (option === '--max-redirs') request.settings.maxRedirects = Number(value())
    else if (['-A', '--user-agent'].includes(option)) request.headers.push(pair('User-Agent', value()))
    else if (['-b', '--cookie'].includes(option)) request.headers.push(pair('Cookie', value()))
    else if (['-e', '--referer'].includes(option)) request.headers.push(pair('Referer', value()))
    else if (['--compressed', '-s', '--silent', '-S', '--show-error', '--http1.1', '--http2', '--globoff', '-g'].includes(option)) continue
    else if (option.startsWith('-')) throw new Error(`Unsupported curl option: ${option}`)
    else if (request.url) throw new Error('Only one curl URL can be imported at a time')
    else request.url = option
  }
  if (!request.url) throw new Error('Curl command is missing a URL')
  if (queryData) { request.url += `${request.url.includes('?') ? '&' : '?'}${data.join('&')}`; request.method = 'GET' }
  else if (data.length) {
    const contentType = request.headers.find((row) => row.key.toLowerCase() === 'content-type')?.value ?? ''
    request.body = /x-www-form-urlencoded/i.test(contentType)
      ? { type: 'urlencoded', fields: [...new URLSearchParams(data.join('&'))].map(([key, value]) => pair(key, value)) }
      : { type: 'raw', text: data.join('&'), language: /json/i.test(contentType) || /^[\s]*[\[{]/.test(data[0]) ? 'json' : 'text' }
  }
  if (digest && request.auth.type === 'basic') request.auth = { ...request.auth, type: 'digest' }
  if (!explicitMethod && !queryData && request.body.type !== 'none') request.method = 'POST'
  const authorization = request.headers.find((row) => row.key.toLowerCase() === 'authorization' && /^bearer\s+/i.test(row.value))
  const movedToken = Boolean(authorization && !/^Bearer\s+\{\{/i.test(authorization.value))
  if (authorization) { request.auth = { type: 'bearer', token: moveSecret('token', authorization.value.replace(/^bearer\s+/i, ''), secrets) }; request.headers = request.headers.filter((row) => row !== authorization) }
  sanitizeRequest(request, secrets)
  return { request, movedToken, secrets }
}

function encodeData(content: string): string {
  const index = content.indexOf('=')
  return index < 0 ? encodeURIComponent(content) : `${content.slice(0, index)}=${encodeURIComponent(content.slice(index + 1))}`
}

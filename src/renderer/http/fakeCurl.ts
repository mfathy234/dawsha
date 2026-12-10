import type { HttpMethod, HttpRequest, KeyValue } from '../../shared/http/types'
import { HTTP_METHODS } from '../../shared/http/types'
import { blankRequest, splitQuery } from './requestModel'

function tokenize(text: string): string[] {
  const source = text.replace(/\\\r?\n|\^\r?\n|`\r?\n/g, ' ').trim()
  const tokens: string[] = []
  let current = ''
  let quote: string | null = null
  let started = false
  for (let at = 0; at < source.length; at += 1) {
    const char = source[at]
    if (quote) {
      if (char === quote) quote = null
      else if (char === '\\' && quote === '"' && at + 1 < source.length) current += source[++at]
      else current += char
    } else if (char === '"' || char === "'") {
      quote = char
      started = true
    } else if (/\s/.test(char)) {
      if (current !== '' || started) tokens.push(current)
      current = ''
      started = false
    } else current += char
  }
  if (current !== '' || started) tokens.push(current)
  return tokens
}

export type FakeCurlResult = { ok: true; request: HttpRequest; movedToken: boolean } | { ok: false; error: string }

export function parseCurlText(text: string): FakeCurlResult {
  const tokens = tokenize(text)
  if (!/^curl(\.exe)?$/i.test(tokens[0] ?? '')) return { ok: false, error: 'It must start with curl' }
  let method: string | null = null
  let url = ''
  let body = ''
  const headers: KeyValue[] = []
  for (let at = 1; at < tokens.length; at += 1) {
    const token = tokens[at]
    const next = (): string => tokens[++at] ?? ''
    if (token === '-X' || token === '--request') method = next().toUpperCase()
    else if (token === '-H' || token === '--header') {
      const header = next()
      const cut = header.indexOf(':')
      if (cut > 0) headers.push({ key: header.slice(0, cut).trim(), value: header.slice(cut + 1).trim(), enabled: true })
    } else if (/^(-d|--data|--data-raw|--data-binary|--data-ascii|--json)$/.test(token)) body = next()
    else if (token === '--url') url = next()
    else if (!token.startsWith('-') && url === '') url = token
  }
  if (url === '') return { ok: false, error: 'No URL found' }
  const split = splitQuery(url)
  const bearer = headers.findIndex((row) => /^authorization$/i.test(row.key) && /^bearer /i.test(row.value))
  const request: HttpRequest = {
    ...blankRequest('Pasted curl'),
    method: (HTTP_METHODS.includes(method as HttpMethod) ? method : body ? 'POST' : 'GET') as HttpMethod,
    url: split.url,
    params: split.params,
    headers: headers.filter((_, index) => index !== bearer),
    auth: bearer >= 0 ? { type: 'bearer', token: '{{token}}' } : { type: 'none' }
  }
  if (body) {
    let text = body
    try {
      text = JSON.stringify(JSON.parse(body), null, 2)
    } catch {
      text = body
    }
    request.body = { type: 'raw', language: text === body ? 'text' : 'json', text }
  }
  return { ok: true, request, movedToken: bearer >= 0 }
}

export function snippetFor(request: HttpRequest, language: string, includeSecrets: boolean): string {
  const query = request.params.filter((row) => row.enabled && row.key !== '').map((row) => `${encodeURIComponent(row.key)}=${encodeURIComponent(row.value)}`)
  const url = request.url + (query.length > 0 ? `?${query.join('&')}` : '')
  const headers = request.headers.filter((row) => row.enabled && row.key !== '')
  if (request.auth.type === 'bearer') headers.push({ key: 'Authorization', value: `Bearer ${includeSecrets ? request.auth.token : '••••••'}`, enabled: true })
  const body = request.body.type === 'raw' ? request.body.text : ''
  if (language === 'fetch') return `const res = await fetch('${url}', {\n  method: '${request.method}',\n  headers: {\n${headers.map((row) => `    '${row.key}': '${row.value}',`).join('\n')}\n  },${body ? `\n  body: ${JSON.stringify(body)},` : ''}\n})\nconst data = await res.json()`
  if (language === 'python') return `import requests\n\nres = requests.${request.method.toLowerCase()}(\n    "${url}",\n    headers={\n${headers.map((row) => `        "${row.key}": "${row.value}",`).join('\n')}\n    },${body ? `\n    data=${JSON.stringify(body)},` : ''}\n)\nprint(res.json())`
  if (language === 'csharp') return `using var client = new HttpClient();\nvar request = new HttpRequestMessage(HttpMethod.${request.method[0] + request.method.slice(1).toLowerCase()}, "${url}");\n${headers.map((row) => `request.Headers.TryAddWithoutValidation("${row.key}", "${row.value}");`).join('\n')}\nvar response = await client.SendAsync(request);`
  if (language === 'http') return `${request.method} ${url}\n${headers.map((row) => `${row.key}: ${row.value}`).join('\n')}${body ? `\n\n${body}` : ''}`
  return [`curl -X ${request.method} '${url}'`, ...headers.map((row) => `  -H '${row.key}: ${row.value}'`), ...(body ? [`  --data-raw '${body.replace(/\s*\n\s*/g, ' ')}'`] : [])].join(' \\\n')
}

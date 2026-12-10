import { pair } from './formatHelpers'
import type { CodeLanguage, HttpRequest, KeyValue } from './types'

const shell = (text: string): string => `'${text.replace(/'/g, `'\\''`)}'`
const cs = (text: string): string => JSON.stringify(text)
const effectiveMethod = (request: HttpRequest): string => request.kind === 'graphql' || request.body.type === 'graphql' ? 'POST' : request.method

export function snippetUrl(request: HttpRequest): string {
  let url = request.url
  for (const row of request.pathVariables.filter((item) => item.enabled)) url = url.replace(new RegExp(`:${row.key.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}(?=/|[?#]|$)`, 'g'), encodeURIComponent(row.value))
  const params = request.params.filter((item) => item.enabled).map((item) => `${encodeURIComponent(item.key)}=${encodeURIComponent(item.value)}`)
  if (request.auth.type === 'apikey' && request.auth.addTo === 'query') params.push(`${encodeURIComponent(request.auth.key)}=${encodeURIComponent(request.auth.value)}`)
  return url + (params.length ? `${url.includes('?') ? '&' : '?'}${params.join('&')}` : '')
}

export function snippetHeaders(request: HttpRequest): KeyValue[] {
  const headers = request.headers.filter((item) => item.enabled).map((item) => ({ ...item }))
  const auth = request.auth
  if (auth.type === 'bearer') headers.push(pair('Authorization', `Bearer ${auth.token}`))
  if (auth.type === 'basic') headers.push(pair('Authorization', `Basic ${btoa(Array.from(new TextEncoder().encode(`${auth.username}:${auth.password}`), (byte) => String.fromCharCode(byte)).join(''))}`))
  if (auth.type === 'apikey' && auth.addTo === 'header') headers.push(pair(auth.key, auth.value))
  const contentType = request.body.type === 'graphql' ? 'application/json' : request.body.type === 'urlencoded' ? 'application/x-www-form-urlencoded' : request.body.type === 'raw' && request.body.language === 'json' ? 'application/json' : ''
  if (contentType && !headers.some((row) => row.key.toLowerCase() === 'content-type')) headers.push(pair('Content-Type', contentType))
  return headers
}

function textBody(request: HttpRequest): string | undefined {
  const body = request.body
  if (body.type === 'raw') return body.text
  if (body.type === 'graphql') {
    let variables: unknown
    try { variables = JSON.parse(body.variables || '{}') } catch { throw new Error('GraphQL variables must be valid JSON') }
    return JSON.stringify({ query: body.query, variables })
  }
  if (body.type === 'urlencoded') return body.fields.filter((row) => row.enabled).map((row) => `${encodeURIComponent(row.key)}=${encodeURIComponent(row.value)}`).join('&')
  return undefined
}

function curl(request: HttpRequest): string {
  const parts = ['curl', '-X', effectiveMethod(request), shell(snippetUrl(request))]
  for (const header of snippetHeaders(request)) parts.push('-H', shell(`${header.key}: ${header.value}`))
  if (request.auth.type === 'basic' || request.auth.type === 'digest') {
    if (request.auth.type === 'digest') parts.push('--digest')
    parts.push('-u', shell(`${request.auth.username}:${request.auth.password}`))
  }
  const body = textBody(request)
  if (body !== undefined) parts.push('--data-raw', shell(body))
  if (request.body.type === 'binary') parts.push('--data-binary', shell(`@${request.body.file}`))
  if (request.body.type === 'form') for (const field of request.body.fields.filter((row) => row.enabled)) parts.push(field.type === 'file' ? '-F' : '--form-string', shell(`${field.key}=${field.type === 'file' ? '@' : ''}${field.value}`))
  if (request.settings.verifySsl === 'off') parts.push('--insecure')
  if (request.settings.followRedirects) parts.push('--location')
  if (request.settings.timeoutMs) parts.push('--max-time', String(request.settings.timeoutMs / 1000))
  return parts.join(' ')
}

function fetchSnippet(request: HttpRequest): string {
  const setup: string[] = []
  const body = textBody(request)
  let expression = body === undefined ? undefined : JSON.stringify(body)
  if (request.body.type === 'form') {
    setup.push('const form = new FormData();')
    for (const field of request.body.fields.filter((row) => row.enabled)) setup.push(`form.append(${JSON.stringify(field.key)}, ${field.type === 'file' ? `new Blob([await (await import('node:fs/promises')).readFile(${JSON.stringify(field.value)})]), ${JSON.stringify(field.value.split(/[\\/]/).pop())}` : JSON.stringify(field.value)});`)
    expression = 'form'
  }
  if (request.body.type === 'binary') expression = `await (await import('node:fs/promises')).readFile(${JSON.stringify(request.body.file)})`
  const options = [`method: ${JSON.stringify(effectiveMethod(request))}`, `headers: ${JSON.stringify(Object.fromEntries(snippetHeaders(request).map((row) => [row.key, row.value])), null, 2)}`]
  if (expression) options.push(`body: ${expression}`)
  return [...setup, `const response = await fetch(${JSON.stringify(snippetUrl(request))}, {\n  ${options.join(',\n  ')}\n});`, 'console.log(response.status, await response.text());'].join('\n')
}

function pythonSnippet(request: HttpRequest): string {
  const args = [`${JSON.stringify(effectiveMethod(request))}, ${JSON.stringify(snippetUrl(request))}`, `headers=${JSON.stringify(Object.fromEntries(snippetHeaders(request).map((row) => [row.key, row.value])))}`]
  const body = textBody(request)
  if (body !== undefined) args.push(`data=${JSON.stringify(body)}`)
  if (request.body.type === 'binary') args.push(`data=open(${JSON.stringify(request.body.file)}, "rb")`)
  if (request.body.type === 'form') {
    const fields = request.body.fields.filter((row) => row.enabled)
    args.push(`files=[${fields.map((row) => `(${JSON.stringify(row.key)}, ${row.type === 'file' ? `open(${JSON.stringify(row.value)}, "rb")` : `(None, ${JSON.stringify(row.value)})`})`).join(', ')}]`)
  }
  if (request.auth.type === 'basic') args.push(`auth=(${JSON.stringify(request.auth.username)}, ${JSON.stringify(request.auth.password)})`)
  return `import requests\n\nresponse = requests.request(${args.join(',\n    ')})\nprint(response.status_code, response.text)`
}

function csharpSnippet(request: HttpRequest): string {
  const lines = ['using System.Net.Http;', 'using System.Text;', '', 'using var client = new HttpClient();', `using var request = new HttpRequestMessage(new HttpMethod(${cs(effectiveMethod(request))}), ${cs(snippetUrl(request))});`]
  const body = textBody(request)
  if (body !== undefined) lines.push(`request.Content = new StringContent(${cs(body)}, Encoding.UTF8);`)
  if (request.body.type === 'binary') lines.push(`request.Content = new StreamContent(System.IO.File.OpenRead(${cs(request.body.file)}));`)
  if (request.body.type === 'form') {
    lines.push('var form = new MultipartFormDataContent();')
    for (const row of request.body.fields.filter((item) => item.enabled)) lines.push(`form.Add(${row.type === 'file' ? `new StreamContent(System.IO.File.OpenRead(${cs(row.value)}))` : `new StringContent(${cs(row.value)})`}, ${cs(row.key)}${row.type === 'file' ? `, ${cs(row.value.split(/[\\/]/).pop() ?? row.value)}` : ''});`)
    lines.push('request.Content = form;')
  }
  for (const header of snippetHeaders(request)) lines.push(`${header.key.toLowerCase() === 'content-type' ? 'request.Content?.Headers' : 'request.Headers'}.TryAddWithoutValidation(${cs(header.key)}, ${cs(header.value)});`)
  if (request.auth.type === 'basic') lines.push(`request.Headers.Authorization = new System.Net.Http.Headers.AuthenticationHeaderValue("Basic", Convert.ToBase64String(Encoding.UTF8.GetBytes(${cs(`${request.auth.username}:${request.auth.password}`)})));`)
  return [...lines, 'using var response = await client.SendAsync(request);', 'Console.WriteLine(await response.Content.ReadAsStringAsync());'].join('\n')
}

export function generateSnippet(request: HttpRequest, language: CodeLanguage): string {
  if (language === 'curl') return curl(request)
  if (language === 'fetch') return fetchSnippet(request)
  if (language === 'python') return pythonSnippet(request)
  if (language === 'csharp') return csharpSnippet(request)
  const url = snippetUrl(request)
  let host = '', path = url
  try { const parsed = new URL(url); host = parsed.host; path = parsed.pathname + parsed.search } catch { /* Keep template URLs readable. */ }
  return [`${effectiveMethod(request)} ${path} HTTP/1.1`, ...(host ? [`Host: ${host}`] : []), ...snippetHeaders(request).map((row) => `${row.key}: ${row.value}`), '', textBody(request) ?? ''].join('\n')
}

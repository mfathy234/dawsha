import { addRequest, method, newCollection, newRequest, pair, uid, type Document } from './formatHelpers'
import type { Collection, HttpRequest } from './types'

function parseHeader(line: string): ReturnType<typeof pair> | null {
  const colon = line.indexOf(':')
  return colon > 0 ? pair(line.slice(0, colon).trim(), line.slice(colon + 1).trim()) : null
}

export function importDotHttp(text: string): Collection {
  const collection = newCollection('HTTP requests')
  text = text.replace(/^\s*@([\w.-]+)\s*=\s*(.*)$/gm, (_line, key: string, value: string) => { collection.variables.push(pair(key, value.trim())); return '' })
  for (const section of text.replace(/\r\n/g, '\n').split(/^###/m)) {
    const lines = section.split('\n')
    const start = lines.findIndex((line) => /^(?:GET|POST|PUT|PATCH|DELETE|HEAD|OPTIONS)\s+\S+/i.test(line.trim()))
    if (start < 0) continue
    const match = lines[start].trim().match(/^(\w+)\s+(.*?)(?:\s+HTTP\/[\d.]+)?$/)!
    const name = lines.slice(0, start).map((line) => line.trim()).find((line) => line && !line.startsWith('#') && !line.startsWith('//'))
    const request = newRequest(name ?? `${match[1]} ${match[2]}`, match[2])
    request.method = method(match[1])
    let index = start + 1
    for (; index < lines.length && lines[index].trim(); index++) {
      const header = parseHeader(lines[index])
      if (header) request.headers.push(header)
    }
    const body = lines.slice(index + 1).join('\n').trim()
    if (body.startsWith('< ')) request.body = { type: 'binary', file: body.slice(2).trim() }
    else if (body) request.body = { type: 'raw', language: /json/i.test(request.headers.find((row) => row.key.toLowerCase() === 'content-type')?.value ?? '') ? 'json' : 'text', text: body }
    addRequest(collection, request)
  }
  if (!collection.order.length) throw new Error('No requests found in .http/.rest input')
  return collection
}

function insomniaRequest(resource: Document): HttpRequest {
  const request = newRequest(String(resource.name ?? 'Request'), String(resource.url ?? '').replace(/\{%\s*([^%]+)\s*%\}/g, '{{$1}}'))
  request.method = method(resource.method)
  request.headers = (resource.headers ?? []).map((row: Document) => pair(String(row.name ?? ''), row.value, !row.disabled))
  request.params = (resource.parameters ?? []).map((row: Document) => pair(String(row.name ?? ''), row.value, !row.disabled))
  const auth = resource.authentication ?? {}
  if (auth.type === 'bearer') request.auth = { type: 'bearer', token: String(auth.token ?? '') }
  if (auth.type === 'basic' || auth.type === 'digest') request.auth = { type: auth.type, username: String(auth.username ?? ''), password: String(auth.password ?? '') }
  if (auth.type === 'apikey') request.auth = { type: 'apikey', key: String(auth.key ?? ''), value: String(auth.value ?? ''), addTo: auth.addTo === 'query' ? 'query' : 'header' }
  const body = resource.body ?? {}
  if (body.mimeType === 'application/x-www-form-urlencoded') request.body = { type: 'urlencoded', fields: (body.params ?? []).map((row: Document) => pair(row.name, row.value, !row.disabled)) }
  else if (body.mimeType === 'multipart/form-data') request.body = { type: 'form', fields: (body.params ?? []).map((row: Document) => ({ ...pair(row.name, row.type === 'file' ? row.fileName : row.value, !row.disabled), type: row.type === 'file' ? 'file' : 'text' })) }
  else if (body.text) request.body = { type: 'raw', language: /json/i.test(body.mimeType ?? '') ? 'json' : 'text', text: String(body.text) }
  return request
}

export function importInsomnia(input: Document): Collection[] {
  if (input.__export_format !== 4 || !Array.isArray(input.resources)) throw new Error('Expected an Insomnia v4 JSON export')
  const resources: Document[] = input.resources
  const workspaces = resources.filter((resource) => resource._type === 'workspace')
  if (!workspaces.length) workspaces.push({ _id: null, name: 'Insomnia' })
  return workspaces.map((workspace) => {
    const collection = newCollection(String(workspace.name))
    const walk = (parent: string | null, folder?: string, depth = 0): void => {
      if (depth > 50) throw new Error('Insomnia folders are nested too deeply')
      for (const resource of resources.filter((row) => row.parentId === parent || (!parent && !row.parentId))) {
        if (resource._type === 'request_group') {
          const id = uid()
          collection.folders[id] = { id, name: String(resource.name), auth: { type: 'inherit' }, scripts: { preRequest: '', postResponse: '' }, order: [] }
          ;(folder ? collection.folders[folder].order : collection.order).push(id)
          walk(resource._id, id, depth + 1)
        } else if (resource._type === 'request') addRequest(collection, insomniaRequest(resource), folder)
        else if (resource._type === 'environment') for (const [key, value] of Object.entries(resource.data ?? {})) collection.variables.push(pair(key, typeof value === 'string' ? value : JSON.stringify(value)))
      }
    }
    walk(workspace._id)
    return collection
  })
}

export function importHar(input: Document): Collection {
  if (!Array.isArray(input.log?.entries)) throw new Error('Expected a HAR document with log.entries')
  const collection = newCollection('HAR import')
  for (const entry of input.log.entries) {
    const source = entry.request ?? {}, response = entry.response ?? {}
    const request = newRequest(String(entry.comment ?? `${source.method} ${source.url}`), String(source.url ?? ''))
    request.method = method(source.method)
    request.headers = (source.headers ?? []).map((row: Document) => pair(row.name, row.value))
    if (source.postData?.params) request.body = { type: 'urlencoded', fields: source.postData.params.map((row: Document) => pair(row.name, row.value)) }
    else if (source.postData?.text) request.body = { type: 'raw', language: /json/i.test(source.postData.mimeType ?? '') ? 'json' : 'text', text: source.postData.text }
    request.examples.push({ id: uid(), name: String(response.statusText ?? 'Response'), status: Number(response.status ?? 200), headers: (response.headers ?? []).map((row: Document) => pair(row.name, row.value)), body: String(response.content?.text ?? '') })
    addRequest(collection, request)
  }
  return collection
}

/** Bruno text format is intentionally best effort; scripting and advanced tags are retained as warnings upstream. */
export function importBruno(text: string): Collection {
  const collection = newCollection('Bruno import')
  const documents = text.split(/\r?\n###\r?\n/).filter(part => part.trim())
  if (documents.length > 1) {
    for (const document of documents) {
      const imported = importBruno(document)
      Object.assign(collection.requests, imported.requests); collection.order.push(...imported.order)
    }
    return collection
  }
  const blocks = Object.fromEntries([...text.matchAll(/^([\w:-]+)\s*\{\s*\n([\s\S]*?)^\}/gm)].map((match) => [match[1], match[2].trim()]))
  const fields = (block: string): ReturnType<typeof pair>[] => (blocks[block] ?? '').split('\n').map((line) => parseHeader(line.trim())).filter((row): row is ReturnType<typeof pair> => Boolean(row))
  const meta = Object.fromEntries(fields('meta').map((row) => [row.key, row.value]))
  const verb = Object.keys(blocks).find((key) => /^(get|post|put|patch|delete|head|options)$/i.test(key))
  if (!verb) throw new Error('No HTTP request block found in Bruno input')
  const config = Object.fromEntries(fields(verb).map((row) => [row.key, row.value]))
  const request = newRequest(meta.name || 'Bruno request', config.url ?? '')
  request.method = method(verb)
  request.headers = fields('headers')
  request.params = fields('params:query')
  request.pathVariables = fields('params:path')
  if (blocks['body:json']) request.body = { type: 'raw', language: 'json', text: blocks['body:json'] }
  else if (blocks['body:text']) request.body = { type: 'raw', language: 'text', text: blocks['body:text'] }
  else if (blocks['body:form-urlencoded']) request.body = { type: 'urlencoded', fields: fields('body:form-urlencoded') }
  const bearer = Object.fromEntries(fields('auth:bearer').map((row) => [row.key, row.value]))
  if (bearer.token) request.auth = { type: 'bearer', token: bearer.token }
  const basic = Object.fromEntries(fields('auth:basic').map((row) => [row.key, row.value]))
  if (basic.username) request.auth = { type: 'basic', username: basic.username, password: basic.password ?? '' }
  request.scripts.preRequest = blocks['script:pre-request'] ?? ''
  request.scripts.postResponse = blocks['script:post-response'] ?? ''
  addRequest(collection, request)
  return collection
}

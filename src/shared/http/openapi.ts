import { addRequest, method, newCollection, newRequest, pair, uid, type Document } from './formatHelpers'
import type { Auth, Collection, HttpRequest } from './types'

function deref(value: Document, document: Document): Document {
  if (!value?.$ref?.startsWith('#/')) return value ?? {}
  const resolved = value.$ref.slice(2).split('/').reduce((current: Document, key: string) => current?.[key.replace(/~1/g, '/').replace(/~0/g, '~')], document)
  return resolved ?? value
}

function sample(schema: Document = {}, depth = 0): unknown {
  if (depth > 6) return null
  if (schema.example !== undefined) return schema.example
  if (schema.default !== undefined) return schema.default
  if (schema.enum?.length) return schema.enum[0]
  if (schema.type === 'object' || schema.properties) return Object.fromEntries(Object.entries(schema.properties ?? {}).map(([key, value]) => [key, sample(value as Document, depth + 1)]))
  if (schema.type === 'array') return [sample(schema.items, depth + 1)]
  if (schema.type === 'integer' || schema.type === 'number') return 0
  if (schema.type === 'boolean') return false
  return ''
}

function contentExample(content: Document): unknown {
  if (content.example !== undefined) return content.example
  const example = Object.values(content.examples ?? {})[0] as Document | undefined
  return example?.value ?? sample(content.schema)
}

function securityAuth(operation: Document, document: Document): Auth {
  const security = operation.security ?? document.security ?? []
  const name = Object.keys(security[0] ?? {})[0]
  const scheme = document.components?.securitySchemes?.[name] ?? document.securityDefinitions?.[name]
  if (!scheme) return { type: 'inherit' }
  if (scheme.type === 'apiKey') return { type: 'apikey', key: String(scheme.name), value: `{{${name}}}`, addTo: scheme.in === 'query' ? 'query' : 'header' }
  if (scheme.type === 'basic' || scheme.scheme === 'basic') return { type: 'basic', username: '{{username}}', password: '{{password}}' }
  if (scheme.scheme === 'bearer' || scheme.type === 'oauth2' || scheme.type === 'openIdConnect') return { type: 'bearer', token: '{{token}}' }
  return { type: 'none' }
}

function fillParameters(request: HttpRequest, parameters: Document[], document: Document): void {
  for (const original of parameters) {
    const parameter = deref(original, document)
    const value = parameter.example ?? parameter.default ?? sample(deref(parameter.schema ?? parameter, document))
    const row = pair(String(parameter.name ?? ''), typeof value === 'object' ? JSON.stringify(value) : value)
    if (parameter.in === 'path') request.pathVariables.push(row)
    else if (parameter.in === 'query') request.params.push(row)
    else if (parameter.in === 'header') request.headers.push(row)
    else if (parameter.in === 'body') request.body = { type: 'raw', language: 'json', text: JSON.stringify(value, null, 2) }
    else if (parameter.in === 'formData') {
      if (request.body.type !== 'form') request.body = { type: 'form', fields: [] }
      request.body.fields.push({ ...row, type: parameter.type === 'file' ? 'file' : 'text' })
    }
  }
}

function fillContent(request: HttpRequest, operation: Document, document: Document): void {
  const body = deref(operation.requestBody, document)
  const entries = Object.entries(body.content ?? {})
  const [mime, content] = (entries.find(([key]) => key.includes('json')) ?? entries[0] ?? []) as [string?, Document?]
  if (mime && content) {
    if (mime !== 'multipart/form-data') request.headers.push(pair('Content-Type', mime))
    if (mime === 'multipart/form-data') request.body = { type: 'form', fields: Object.entries(deref(content.schema, document).properties ?? {}).map(([key, value]) => {
      const schema = deref(value as Document, document)
      return { ...pair(key, sample(schema)), type: schema.format === 'binary' || schema.format === 'base64' ? 'file' as const : 'text' as const }
    }) }
    else if (mime === 'application/x-www-form-urlencoded') request.body = { type: 'urlencoded', fields: Object.entries((contentExample(content) ?? {}) as Document).map(([key, value]) => pair(key, value)) }
    else request.body = { type: 'raw', language: mime.includes('json') ? 'json' : mime.includes('xml') ? 'xml' : 'text', text: mime.includes('json') ? JSON.stringify(contentExample(content), null, 2) : String(contentExample(content) ?? '') }
  }
  for (const [code, original] of Object.entries(operation.responses ?? {})) {
    if (!/^\d{3}$/.test(code)) continue
    const response = deref(original as Document, document)
    const entry = Object.entries(response.content ?? {})[0] as [string, Document] | undefined
    const value = entry ? contentExample(entry[1]) : Object.values(response.examples ?? {})[0] ?? ''
    request.examples.push({ id: uid(), name: String(response.description ?? code), status: Number(code), headers: entry ? [pair('Content-Type', entry[0])] : [], body: typeof value === 'string' ? value : JSON.stringify(value, null, 2) })
  }
}

export function importOpenApi(document: Document): Collection {
  if (!document.openapi && !document.swagger) throw new Error('Expected an OpenAPI 3 or Swagger 2 document')
  const collection = newCollection(String(document.info?.title ?? 'OpenAPI'))
  collection.docs = document.info?.description
  const server = document.servers?.[0]
  const base = server ? String(server.url).replace(/\{([^{}]+)\}/g, '{{$1}}') : `${document.schemes?.[0] ?? 'https'}://${document.host ?? 'localhost'}${document.basePath ?? ''}`
  for (const [key, value] of Object.entries(server?.variables ?? {})) collection.variables.push(pair(key, (value as Document).default))
  for (const [path, original] of Object.entries(document.paths ?? {})) {
    const pathItem = deref(original as Document, document)
    for (const [verb, operation] of Object.entries(pathItem)) {
      if (!['get', 'post', 'put', 'patch', 'delete', 'head', 'options'].includes(verb)) continue
      const op = operation as Document
      const request = newRequest(String(op.summary ?? op.operationId ?? `${verb.toUpperCase()} ${path}`), `${base.replace(/\/$/, '')}${path.replace(/\{([^{}]+)\}/g, ':$1')}`)
      request.method = method(verb)
      request.docs = op.description
      request.auth = securityAuth(op, document)
      fillParameters(request, [...pathItem.parameters ?? [], ...op.parameters ?? []], document)
      fillContent(request, op, document)
      addRequest(collection, request)
    }
  }
  return collection
}

import { addRequest, method, newCollection, newRequest, pair, uid, type Document } from './formatHelpers'
import type { Auth, Collection, HttpRequest, KeyValue, RequestBody, Scripts } from './types'

export const postmanPairs = (values: Document[] = []): KeyValue[] => values.map((value) => ({ ...pair(String(value.key ?? value.name ?? ''), value.value, value.disabled !== true), ...(value.description ? { description: String(value.description) } : {}) }))

export function postmanScripts(events: Document[] = []): Scripts {
  const script = (listen: string): string => events.filter((event) => event.listen === listen).map((event) => Array.isArray(event.script?.exec) ? event.script.exec.join('\n') : String(event.script?.exec ?? '')).join('\n')
  return { preRequest: script('prerequest'), postResponse: script('test') }
}

export function postmanAuth(input?: Document): Auth {
  if (!input) return { type: 'inherit' }
  const values = Object.fromEntries((input[input.type] ?? []).map((entry: Document) => [entry.key, String(entry.value ?? '')])) as Record<string, string>
  if (input.type === 'noauth') return { type: 'none' }
  if (input.type === 'bearer') return { type: 'bearer', token: values.token ?? '' }
  if (['basic', 'digest', 'ntlm'].includes(input.type)) return { type: input.type, username: values.username ?? '', password: values.password ?? '', ...(input.type === 'ntlm' ? { domain: values.domain } : {}) } as Auth
  if (input.type === 'apikey') return { type: 'apikey', key: values.key ?? '', value: values.value ?? '', addTo: values.in === 'query' ? 'query' : 'header' }
  if (input.type === 'awsv4') return { type: 'aws', accessKey: values.accessKey ?? '', secretKey: values.secretKey ?? '', region: values.region ?? '', service: values.service ?? '', sessionToken: values.sessionToken }
  if (input.type === 'oauth2') return { type: 'oauth2', grant: (values.grant_type || 'client_credentials') as 'client_credentials', tokenUrl: values.accessTokenUrl ?? '', authUrl: values.authUrl, clientId: values.clientId ?? '', clientSecret: values.clientSecret, username: values.username, password: values.password, scope: values.scope, tokenVariable: values.tokenVariable ?? 'accessToken' }
  return { type: 'inherit' }
}

export function postmanBody(input?: Document): RequestBody {
  if (!input) return { type: 'none' }
  if (input.mode === 'raw') {
    const language = input.options?.raw?.language ?? 'text'
    return { type: 'raw', text: String(input.raw ?? ''), language: ['json', 'xml', 'html', 'javascript'].includes(language) ? language : 'text' }
  }
  if (input.mode === 'urlencoded') return { type: 'urlencoded', fields: postmanPairs(input.urlencoded) }
  if (input.mode === 'formdata') return { type: 'form', fields: (input.formdata ?? []).map((field: Document) => ({ ...pair(String(field.key ?? ''), field.type === 'file' ? (Array.isArray(field.src) ? field.src[0] : field.src) : field.value, field.disabled !== true), type: field.type === 'file' ? 'file' : 'text' })) }
  if (input.mode === 'file') return { type: 'binary', file: String(input.file?.src ?? '') }
  if (input.mode === 'graphql') return { type: 'graphql', query: String(input.graphql?.query ?? ''), variables: String(input.graphql?.variables ?? '{}') }
  return { type: 'none' }
}

function requestFromItem(item: Document): HttpRequest {
  const input: Document = typeof item.request === 'string' ? { url: item.request } : (item.request ?? {})
  const url: Document = typeof input.url === 'string' ? { raw: input.url } : input.url ?? {}
  const request = newRequest(String(item.name ?? 'Request'), String(url.raw ?? `${url.protocol ?? 'https'}://${Array.isArray(url.host) ? url.host.join('.') : url.host ?? ''}/${Array.isArray(url.path) ? url.path.join('/') : url.path ?? ''}`))
  request.method = method(input.method)
  request.headers = postmanPairs(input.header)
  // raw URLs already contain enabled query values; strip them once and retain the editable query rows.
  request.params = postmanPairs(url.query)
  if (request.params.length) request.url = request.url.split('?')[0]
  request.pathVariables = postmanPairs(url.variable)
  request.auth = postmanAuth(input.auth)
  request.body = postmanBody(input.body)
  if (request.body.type === 'graphql') request.kind = 'graphql'
  request.scripts = postmanScripts(item.event)
  request.docs = typeof input.description === 'string' ? input.description : input.description?.content
  request.examples = (item.response ?? []).map((response: Document) => ({ id: uid(), name: String(response.name ?? 'Example'), status: Number(response.code ?? 200), headers: postmanPairs(response.header), body: String(response.body ?? '') }))
  return request
}

export function importPostman(input: Document): Collection {
  const collection = newCollection(String(input.info?.name ?? input.name ?? 'Imported collection'))
  collection.auth = postmanAuth(input.auth)
  collection.scripts = postmanScripts(input.event)
  collection.variables = postmanPairs(input.variable)
  collection.docs = typeof input.info?.description === 'string' ? input.info.description : input.info?.description?.content
  const walk = (items: Document[], parent?: string): void => {
    for (const item of items) {
      if (Array.isArray(item.item)) {
        const id = uid()
        collection.folders[id] = { id, name: String(item.name ?? 'Folder'), auth: postmanAuth(item.auth), scripts: postmanScripts(item.event), order: [] }
        ;(parent ? collection.folders[parent].order : collection.order).push(id)
        walk(item.item, id)
      } else addRequest(collection, requestFromItem(item), parent)
    }
  }
  walk(input.item ?? [])
  return collection
}

function exportAuth(auth: Auth): unknown {
  if (auth.type === 'inherit') return undefined
  if (auth.type === 'none') return { type: 'noauth' }
  const type = auth.type === 'aws' ? 'awsv4' : auth.type
  const keys: Record<string, string> = { addTo: 'in', grant: 'grant_type', tokenUrl: 'accessTokenUrl' }
  return { type, [type]: Object.entries(auth).filter(([key, value]) => key !== 'type' && value !== undefined).map(([key, value]) => ({ key: keys[key] ?? key, value, type: 'string' })) }
}

const exportPairs = (rows: KeyValue[]): unknown[] => rows.map((row) => ({ key: row.key, value: row.value, disabled: !row.enabled, ...(row.description ? { description: row.description } : {}) }))
const exportScripts = (scripts: Scripts): unknown[] => ([['prerequest', scripts.preRequest], ['test', scripts.postResponse]]).filter(([, text]) => text).map(([listen, text]) => ({ listen, script: { type: 'text/javascript', exec: text.split('\n') } }))

function exportBody(body: RequestBody): unknown {
  if (body.type === 'none') return undefined
  if (body.type === 'raw') return { mode: 'raw', raw: body.text, options: { raw: { language: body.language } } }
  if (body.type === 'urlencoded') return { mode: 'urlencoded', urlencoded: exportPairs(body.fields) }
  if (body.type === 'form') return { mode: 'formdata', formdata: body.fields.map((field) => ({ key: field.key, type: field.type, disabled: !field.enabled, ...(field.type === 'file' ? { src: field.value } : { value: field.value }) })) }
  if (body.type === 'binary') return { mode: 'file', file: { src: body.file } }
  return { mode: 'graphql', graphql: { query: body.query, variables: body.variables } }
}

export function exportPostman(collection: Collection): unknown {
  const walk = (order: string[]): unknown[] => order.map((id) => {
    const folder = collection.folders[id]
    if (folder) return { name: folder.name, auth: exportAuth(folder.auth), event: exportScripts(folder.scripts), item: walk(folder.order) }
    const request = collection.requests[id]
    if (!request) return null
    return { name: request.name, event: exportScripts(request.scripts), request: { method: request.method, auth: exportAuth(request.auth), header: exportPairs(request.headers), url: { raw: request.url, query: exportPairs(request.params), variable: exportPairs(request.pathVariables) }, body: exportBody(request.body), description: request.docs }, response: request.examples.map((example) => ({ name: example.name, code: example.status, header: exportPairs(example.headers), body: example.body })) }
  }).filter(Boolean)
  return { info: { name: collection.name, _postman_id: collection.id, schema: 'https://schema.getpostman.com/json/collection/v2.1.0/collection.json', description: collection.docs }, auth: exportAuth(collection.auth), event: exportScripts(collection.scripts), variable: exportPairs(collection.variables), item: walk(collection.order) }
}

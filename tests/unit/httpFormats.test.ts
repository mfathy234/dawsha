import { describe, expect, it } from 'vitest'
import { parseCurl } from '../../src/shared/http/curl'
import { generateSnippet } from '../../src/shared/http/snippets'
import { exportPostman, importText } from '../../src/shared/http/import'

describe('HTTP curl and snippets', () => {
  it('round trips quoted JSON, headers and an apostrophe through curl', () => {
    const parsed = parseCurl(`curl -X PATCH 'https://example.test/items?q=hello' -H 'Content-Type: application/json' --data-raw '{"name":"O'\\''Brien"}'`)
    const again = parseCurl(generateSnippet(parsed.request, 'curl')).request
    expect(again.method).toBe('PATCH')
    expect(again.url).toBe(parsed.request.url)
    expect(again.body).toEqual(parsed.request.body)
    expect(again.headers).toEqual(parsed.request.headers)
  })

  it('moves literal credentials out of curl requests', () => {
    const result = parseCurl(`curl https://example.test -H 'Authorization: Bearer hunter2' -H 'X-Api-Key: private-api-key'`)
    expect(result.movedToken).toBe(true)
    expect(result.request.auth).toEqual({ type: 'bearer', token: '{{token}}' })
    expect(JSON.stringify(result.request)).not.toContain('hunter2')
    expect(JSON.stringify(result.request)).not.toContain('private-api-key')
    expect(Object.values(result.secrets)).toContain('hunter2')
  })

  it('supports multipart files, basic auth, escaped newlines and rejects malformed input', () => {
    const { request, secrets } = parseCurl('curl \\\nhttps://example.test -u user:pass -F "photo=@C:/photo.png" -F "name=hello"')
    expect(request.body).toMatchObject({ type: 'form', fields: [{ key: 'photo', value: 'C:/photo.png', type: 'file' }, { key: 'name', value: 'hello', type: 'text' }] })
    expect(Object.values(secrets)).toContain('pass')
    expect(() => parseCurl("curl 'unterminated")).toThrow(/quote/i)
    expect(() => parseCurl('curl --unknown x')).toThrow(/unsupported/i)
    expect(() => parseCurl('curl')).toThrow(/url/i)
  })

  it('generates executable language forms with the actual method and body', () => {
    const { request } = parseCurl(`curl -X POST https://example.test -H 'Content-Type: application/json' -d '{"ok":true}'`)
    expect(generateSnippet(request, 'fetch')).toContain('fetch(')
    expect(generateSnippet(request, 'csharp')).toContain('HttpClient')
    expect(generateSnippet(request, 'python')).toContain('requests.request(')
    expect(generateSnippet(request, 'http')).toContain('POST / HTTP/1.1')
    for (const language of ['fetch', 'csharp', 'python', 'http'] as const) expect(generateSnippet(request, language)).toContain('example.test')
  })

  it('round trips urlencoded, digest and binary requests and preserves JSON whitespace', () => {
    const urlencoded = parseCurl("curl https://example.test -H 'Content-Type: application/x-www-form-urlencoded' --data-urlencode 'name=hello world'").request
    expect(urlencoded.body).toMatchObject({ type: 'urlencoded', fields: [{ key: 'name', value: 'hello world' }] })
    const digest = parseCurl("curl --digest -u 'me:{{password}}' https://example.test").request
    expect(parseCurl(generateSnippet(digest, 'curl')).request.auth).toEqual(digest.auth)
    expect(parseCurl('curl https://example.test --data @body.txt').request.body).toEqual({ type: 'binary', file: 'body.txt' })
    expect(parseCurl(`curl https://example.test -H 'Content-Type: application/json' -d '{ "name": "Book" }'`).request.body).toMatchObject({ text: '{ "name": "Book" }' })
  })

  it('includes basic authorization in fetch, Python, C# and raw HTTP snippets', () => {
    const { request } = parseCurl("curl -u 'me:{{password}}' https://example.test")
    for (const language of ['fetch', 'python', 'csharp', 'http'] as const) expect(generateSnippet(request, language)).toMatch(/Basic|auth=/)
  })
})

describe('HTTP imports', () => {
  it('round trips a Postman collection with nested folders, variables, scripts and examples', () => {
    const input = { info: { name: 'Shop', schema: 'https://schema.getpostman.com/json/collection/v2.1.0/collection.json' }, variable: [{ key: 'host', value: 'https://example.test' }], event: [{ listen: 'prerequest', script: { exec: ['pm.variables.set("x", "1")'] } }], item: [{ name: 'Products', item: [{ name: 'Create', request: { method: 'POST', url: { raw: '{{host}}/products', variable: [{ key: 'id', value: '1' }] }, body: { mode: 'raw', raw: '{"name":"Book"}', options: { raw: { language: 'json' } } } }, response: [{ name: 'Created', code: 201, body: '{}' }] }] }] }
    const imported = importText('postman-collection', JSON.stringify(input)).collections[0]
    const again = importText('postman-collection', JSON.stringify(exportPostman(imported))).collections[0]
    expect(again.name).toBe('Shop')
    expect(again.variables).toEqual(imported.variables)
    expect(again.scripts).toEqual(imported.scripts)
    expect(Object.values(again.folders)[0].name).toBe('Products')
    expect(Object.values(again.requests)[0]).toMatchObject({ name: 'Create', method: 'POST', examples: [{ name: 'Created', status: 201 }] })
  })

  it('extracts environment, auth and nested JSON body secrets from Postman dumps', () => {
    const result = importText('postman-dump', JSON.stringify({ collections: [{ info: { name: 'Private' }, item: [{ name: 'Login', request: { url: 'https://example.test?api_key=query-secret', method: 'POST', auth: { type: 'basic', basic: [{ key: 'username', value: 'me' }, { key: 'password', value: 'auth-secret' }] }, body: { mode: 'raw', raw: '{"password":"body-secret"}', options: { raw: { language: 'json' } } } } }] }], environments: [{ name: 'Dev', values: [{ key: 'apiToken', value: 'env-secret', type: 'secret' }] }] }))
    const sharedVariables = (variables: typeof result.environments[0]['variables']) => variables.map(({ currentValue: _currentValue, ...variable }) => variable)
    const files = JSON.stringify({ collections: result.collections, environments: result.environments.map((env) => ({ ...env, variables: sharedVariables(env.variables) })), globals: sharedVariables(result.globals ?? []) })
    for (const value of ['query-secret', 'auth-secret', 'body-secret', 'env-secret']) {
      expect(files).not.toContain(value)
      expect(Object.values(result.secrets)).toContain(value)
    }
    expect(result.environments[0].variables[0]).toMatchObject({ type: 'secret', sharedValue: '', currentValue: 'env-secret' })
  })

  it('preserves different same-named secrets in each imported environment', () => {
    const result = importText('postman-dump', JSON.stringify({ environments: [
      { name: 'A', values: [{ key: 'password', value: 'first' }] },
      { name: 'B', values: [{ key: 'password', value: 'second' }] },
    ] }))
    expect(result.environments.map((env) => env.variables[0])).toEqual([
      { key: 'password', type: 'secret', sharedValue: '', currentValue: 'first', enabled: true },
      { key: 'password', type: 'secret', sharedValue: '', currentValue: 'second', enabled: true },
    ])
    expect(result.globals ?? []).toEqual([])
  })

  it('keeps request credentials distinct from same-named imported environment and global secrets', () => {
    const result = importText('postman-dump', JSON.stringify({
      collections: [{ info: { name: 'Requests' }, item: [{ name: 'Read', request: { url: 'https://api.test', auth: { type: 'bearer', bearer: [{ key: 'token', value: 'request-token' }] } } }] }],
      environments: [{ name: 'A', values: [{ key: 'token', value: 'env-token' }] }],
      globals: { values: [{ key: 'token', value: 'global-token' }] },
    }))
    const request = Object.values(result.collections[0].requests)[0]
    expect(request.auth).toEqual({ type: 'bearer', token: '{{token_3}}' })
    expect(result.globals).toEqual([
      { key: 'token', type: 'secret', sharedValue: '', currentValue: 'global-token', enabled: true },
      { key: 'token_3', type: 'secret', sharedValue: '', currentValue: 'request-token', enabled: true },
    ])
  })

  it('removes credentials from GraphQL variables, AWS auth and JSON bodies without language metadata', () => {
    const result = importText('postman-collection', JSON.stringify({ info: { name: 'Private' }, item: [
      { name: 'GraphQL', request: { url: 'https://api.test', method: 'POST', body: { mode: 'graphql', graphql: { query: 'query Read { me { id } }', variables: '{"password":"graphql-secret"}' } } } },
      { name: 'AWS', request: { url: 'https://api.test', method: 'POST', auth: { type: 'awsv4', awsv4: [{ key: 'accessKey', value: 'aws-id-secret' }, { key: 'secretKey', value: 'aws-secret-key' }] }, body: { mode: 'raw', raw: '{"access_token":"json-secret"}' } } },
    ] }))
    const files = JSON.stringify(result.collections)
    for (const value of ['graphql-secret', 'aws-id-secret', 'aws-secret-key', 'json-secret']) {
      expect(files).not.toContain(value)
      expect(Object.values(result.secrets)).toContain(value)
    }
  })

  it('imports multipart OpenAPI bodies with file fields', () => {
    const result = importText('openapi', JSON.stringify({ openapi: '3.0.3', paths: { '/upload': { post: { requestBody: { content: { 'multipart/form-data': { schema: { type: 'object', properties: { image: { type: 'string', format: 'binary' }, title: { type: 'string', example: 'Book' } } } } } }, responses: {} } } } }))
    expect(Object.values(result.collections[0].requests)[0].body).toMatchObject({ type: 'form', fields: [{ key: 'image', type: 'file' }, { key: 'title', value: 'Book', type: 'text' }] })
  })

  it('imports OpenAPI 3 paths, security, body examples and server variables', () => {
    const result = importText('openapi', JSON.stringify({ openapi: '3.0.3', info: { title: 'Pets' }, servers: [{ url: 'https://{region}.test', variables: { region: { default: 'dev' } } }], components: { securitySchemes: { key: { type: 'apiKey', name: 'X-Key', in: 'header' } } }, security: [{ key: [] }], paths: { '/pets/{id}': { parameters: [{ name: 'id', in: 'path', schema: { type: 'integer', default: 2 } }], post: { summary: 'Save pet', requestBody: { content: { 'application/json': { example: { name: 'Dog' } } } }, responses: { '200': { description: 'Saved', content: { 'application/json': { example: { ok: true } } } } } } } } }))
    expect(Object.values(result.collections[0].requests)[0]).toMatchObject({ method: 'POST', url: 'https://{{region}}.test/pets/:id', auth: { type: 'apikey', key: 'X-Key' }, pathVariables: [{ key: 'id', value: '2' }], examples: [{ status: 200 }] })
    expect(() => importText('openapi', 'openapi: 3.0.0')).toThrow(/YAML.*not supported/i)
  })

  it('imports Swagger 2 and .http files with variables and request bodies', () => {
    const swagger = importText('openapi', JSON.stringify({ swagger: '2.0', info: { title: 'Old' }, host: 'api.test', basePath: '/v1', schemes: ['https'], paths: { '/items': { get: { parameters: [{ in: 'query', name: 'limit', default: 10 }], responses: {} } } } }))
    expect(Object.values(swagger.collections[0].requests)[0]).toMatchObject({ url: 'https://api.test/v1/items', params: [{ key: 'limit', value: '10' }] })
    const rest = importText('dothttp', '@host = https://api.test\n### Create\nPOST {{host}}/items HTTP/1.1\nContent-Type: application/json\n\n{"name":"Book"}\n### Read\nGET {{host}}/items')
    expect(Object.values(rest.collections[0].requests)).toMatchObject([{ name: 'Create', method: 'POST', body: { type: 'raw', text: '{"name":"Book"}' } }, { name: 'Read', method: 'GET' }])
    expect(rest.collections[0].variables).toContainEqual({ key: 'host', value: 'https://api.test', enabled: true })
  })

  it('imports HAR, Insomnia v4 and Bruno requests', () => {
    const har = importText('har', JSON.stringify({ log: { entries: [{ request: { method: 'GET', url: 'https://api.test/a', headers: [] }, response: { status: 200, headers: [], content: { text: 'ok' } } }] } }))
    expect(Object.values(har.collections[0].requests)[0].examples[0].body).toBe('ok')
    const insomnia = importText('insomnia', JSON.stringify({ __export_format: 4, resources: [{ _id: 'w', _type: 'workspace', name: 'API' }, { _id: 'f', parentId: 'w', _type: 'request_group', name: 'Group' }, { _id: 'r', parentId: 'f', _type: 'request', name: 'Read', method: 'GET', url: 'https://api.test' }] }))
    expect(Object.values(insomnia.collections[0].folders)[0].name).toBe('Group')
    const bruno = importText('bruno', 'meta {\n name: Bruno request\n}\nget {\n url: https://api.test\n}\nheaders {\n Accept: application/json\n}')
    expect(Object.values(bruno.collections[0].requests)[0]).toMatchObject({ name: 'Bruno request', url: 'https://api.test', method: 'GET' })
  })
})

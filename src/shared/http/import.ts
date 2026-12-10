import { parseCurl } from './curl'
import { addRequest, envVariables, moveSecret, newCollection, sanitizeAuth, sanitizeRequest, secretName, uid, type Document } from './formatHelpers'
import { importBruno, importDotHttp, importHar, importInsomnia } from './importOther'
import { importOpenApi } from './openapi'
import { importPostman } from './postman'
import type { Collection, Environment, EnvVariable, ImportFormat } from './types'
export { exportPostman } from './postman'

export interface ImportedWorkspace {
  collections: Collection[]
  environments: Environment[]
  globals?: EnvVariable[]
  secrets: Record<string, string>
  warnings: string[]
}

function jsonDocument(text: string, format: ImportFormat): Document {
  try {
    const parsed: unknown = JSON.parse(text)
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) throw new Error('Document must be an object')
    return parsed as Document
  } catch (error) {
    if (format === 'openapi' && !text.trim().startsWith('{')) throw new Error('OpenAPI YAML is not supported: this installation has no YAML parser; import JSON instead')
    throw new Error(`Invalid ${format} JSON: ${error instanceof Error ? error.message : String(error)}`)
  }
}

function environment(document: Document, secrets: Record<string, string>): Environment {
  return { id: uid(), name: String(document.name ?? 'Imported environment'), variables: envVariables(document.values ?? document.variables ?? [], secrets) }
}

function cleanCollection(collection: Collection, secrets: Record<string, string>): void {
  sanitizeAuth(collection.auth, secrets)
  for (const folder of Object.values(collection.folders)) sanitizeAuth(folder.auth, secrets)
  for (const variable of collection.variables) if (secretName(variable.key)) variable.value = moveSecret(variable.key, variable.value, secrets)
  for (const request of Object.values(collection.requests)) {
    sanitizeRequest(request, secrets)
    // Examples can contain credentials too; use the same structured redaction as requests.
    for (const example of request.examples) {
      const exampleRequest = { ...request, headers: example.headers, body: { type: 'raw' as const, language: 'json' as const, text: example.body } }
      sanitizeRequest(exampleRequest, secrets)
      if (exampleRequest.body.type === 'raw') example.body = exampleRequest.body.text
    }
  }
}

export function importText(format: ImportFormat, text: string): ImportedWorkspace {
  const result: ImportedWorkspace = { collections: [], environments: [], secrets: {}, warnings: [] }
  if (format === 'curl') {
    const parsed = parseCurl(text)
    const collection = newCollection('Imported curl')
    addRequest(collection, parsed.request)
    result.collections = [collection]
    result.secrets = parsed.secrets
  } else if (format === 'dothttp') result.collections = [importDotHttp(text)]
  else if (format === 'bruno') {
    result.collections = [importBruno(text)]
    result.warnings.push('Bruno import is best effort: advanced tags, tests and collection configuration may need adjustment.')
  } else {
    const document = jsonDocument(text, format)
    if (format === 'postman-collection') result.collections = [importPostman(document)]
    else if (format === 'postman-environment') result.environments = [environment(document, result.secrets)]
    else if (format === 'postman-dump') {
      result.collections = (document.collections ?? []).map((collection: Document) => importPostman(collection))
      result.environments = (document.environments ?? []).map((env: Document) => environment(env, result.secrets))
      if (document.globals) result.globals = envVariables(Array.isArray(document.globals) ? document.globals : document.globals.values ?? [], result.secrets)
    } else if (format === 'openapi') result.collections = [importOpenApi(document)]
    else if (format === 'har') result.collections = [importHar(document)]
    else if (format === 'insomnia') result.collections = importInsomnia(document)
    else throw new Error(`Unsupported import format: ${String(format)}`)
  }
  for (const collection of result.collections) cleanCollection(collection, result.secrets)
  const existingGlobals = new Set(result.globals?.map((variable) => variable.key))
  const environmentKeys = new Set(result.environments.flatMap((env) => env.variables.filter((variable) => variable.type === 'secret').map((variable) => variable.key)))
  const extraSecrets = Object.keys(result.secrets).filter((key) => !existingGlobals.has(key) && !environmentKeys.has(key)).map((key): EnvVariable => ({ key, type: 'secret', sharedValue: '', currentValue: '', enabled: true }))
  if (extraSecrets.length) result.globals = [...result.globals ?? [], ...extraSecrets]
  if (result.collections.some((collection) => collection.scripts.preRequest || collection.scripts.postResponse || Object.values(collection.requests).some((request) => request.scripts.preRequest || request.scripts.postResponse) || Object.values(collection.folders).some((folder) => folder.scripts.preRequest || folder.scripts.postResponse))) result.warnings.push('Imported scripts are skipped until this collection is trusted on this machine.')
  return result
}

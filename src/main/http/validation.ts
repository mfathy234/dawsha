import { isAbsolute } from 'node:path'
import { HTTP_BODY_CAP_MAX_BYTES, HTTP_HISTORY_LIMIT_MAX, HTTP_METHODS, RUN_MAX_ITERATIONS } from '../../shared/http/types'

const obj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v)
const text = (v: unknown): v is string => typeof v === 'string' && v.length <= 32 * 1024 * 1024 && !v.includes('\0')
const id = (v: unknown): v is string => text(v) && v.length > 0 && v.length < 600 && !['__proto__', 'prototype', 'constructor'].includes(v)
const nullableId = (v: unknown): boolean => v === null || id(v)
const project = (v: unknown): boolean => v === null || text(v) && isAbsolute(v)
const rows = (v: unknown): boolean => Array.isArray(v) && v.length < 100000 && v.every(row => obj(row) && text(row.key) && text(row.value) && typeof row.enabled === 'boolean')
const scripts = (v: unknown): boolean => obj(v) && text(v.preRequest) && text(v.postResponse)
const auth = (v: unknown): boolean => obj(v) && ['inherit', 'none', 'bearer', 'basic', 'apikey', 'oauth2', 'digest', 'aws', 'ntlm'].includes(String(v.type))
const request = (v: unknown): boolean => obj(v) && id(v.id) && text(v.name) && ['http', 'graphql', 'websocket'].includes(String(v.kind)) && HTTP_METHODS.includes(v.method as never) && text(v.url) && rows(v.params) && rows(v.pathVariables) && rows(v.headers) && obj(v.body) && ['none', 'raw', 'form', 'urlencoded', 'binary', 'graphql'].includes(String(v.body.type)) && auth(v.auth) && scripts(v.scripts) && obj(v.settings) && Array.isArray(v.examples)
const variables = (v: unknown): boolean => Array.isArray(v) && v.every(row => obj(row) && text(row.key) && ['default', 'secret'].includes(String(row.type)) && text(row.currentValue) && text(row.sharedValue) && typeof row.enabled === 'boolean')
const folder = (v: unknown): boolean => obj(v) && id(v.id) && text(v.name) && auth(v.auth) && scripts(v.scripts) && Array.isArray(v.order) && v.order.every(id)
const environment = (v: unknown): boolean => obj(v) && id(v.id) && text(v.name) && variables(v.variables)
const mock = (v: unknown): boolean => obj(v) && id(v.id) && id(v.collectionId) && text(v.name) && Number.isInteger(v.port) && Number.isFinite(v.delayMs)
const settings = (v: unknown): boolean => obj(v) && ['off', 'ask-writes', 'ask-all', 'never-ask'].includes(String(v.agentAccess)) && Array.isArray(v.trustedWriteEnvironments) && v.trustedWriteEnvironments.every(id) && Number.isInteger(v.historyLimit) && Number(v.historyLimit) >= 0 && Number(v.historyLimit) <= HTTP_HISTORY_LIMIT_MAX && Number.isInteger(v.bodyCapBytes) && Number(v.bodyCapBytes) > 0 && Number(v.bodyCapBytes) <= HTTP_BODY_CAP_MAX_BYTES
const run = (v: unknown): boolean => obj(v) && project(v.projectDir) && id(v.collectionId) && nullableId(v.folderId) && nullableId(v.environmentId) && Array.isArray(v.requestIds) && v.requestIds.every(id) && Number.isInteger(v.iterations) && Number(v.iterations) >= 1 && Number(v.iterations) <= RUN_MAX_ITERATIONS && Number.isFinite(v.delayMs) && Number(v.delayMs) >= 0 && Number(v.delayMs) <= 3600000 && (v.dataFile === null || text(v.dataFile) && isAbsolute(v.dataFile)) && typeof v.keepVariables === 'boolean' && (v.saveResponses === undefined || typeof v.saveResponses === 'boolean') && typeof v.stopOnFailure === 'boolean'
const tab = (v: unknown): boolean => obj(v) && id(v.id) && request(v.draft) && (v.baseline === null || request(v.baseline)) && nullableId(v.collectionId) && nullableId(v.parentId)
const openTabs = (v: unknown): boolean => obj(v) && Array.isArray(v.tabs) && v.tabs.length <= 60 && v.tabs.every(tab) && nullableId(v.activeId)
const saveFile = (v: unknown): boolean => obj(v) && ['response-body', 'run-results'].includes(String(v.purpose)) && text(v.suggestedName) && v.suggestedName.length > 0 && v.suggestedName.length <= 200 && obj(v.source) && (text(v.source.text) !== text(v.source.bodyFile))

export function validateHttpCall(method: string, args: unknown[]): void {
  const [a, b, c, d, e] = args
  let valid = false
  switch (method) {
    case 'settings': case 'approvals': valid = args.length === 0; break
    case 'load': case 'loadTabs': case 'clearHistory': case 'cookies': case 'clearCookies': case 'mocks': valid = project(a); break
    case 'saveCollection': valid = project(a) && obj(b) && id(b.id) && text(b.name) && auth(b.auth) && scripts(b.scripts) && rows(b.variables) && Array.isArray(b.order) && b.order.every(id) && (!b.folders || obj(b.folders) && Object.entries(b.folders).every(([key, value]) => id(key) && folder(value))); break
    case 'saveFolder': valid = project(a) && id(b) && nullableId(c) && folder(d); break
    case 'saveRequest': valid = project(a) && id(b) && nullableId(c) && request(d); break
    case 'deleteCollection': case 'deleteEnvironment': case 'cancel': case 'startMock': case 'stopMock': case 'deleteMock': case 'mockLog': valid = project(a) && id(b); break
    case 'deleteFolder': case 'deleteRequest': valid = project(a) && id(b) && id(c); break
    case 'move': valid = project(a) && id(b) && id(c) && nullableId(d) && Number.isInteger(e); break
    case 'saveEnvironment': valid = project(a) && environment(b); break
    case 'saveGlobals': valid = project(a) && variables(b); break
    case 'setActiveEnvironment': valid = project(a) && nullableId(b); break
    case 'revealSecret': valid = project(a) && id(b) && text(c); break
    case 'send': valid = obj(a) && project(a.projectDir) && request(a.request) && nullableId(a.collectionId) && nullableId(a.environmentId) && (!a.variables || obj(a.variables) && Object.values(a.variables).every(text)) && (a.caller === undefined || obj(a.caller) && (a.caller.paneId === undefined || id(a.caller.paneId))); break
    case 'fetchOAuthToken': valid = project(a) && nullableId(b) && request(c) && nullableId(d); break
    case 'history': valid = project(a) && (b === undefined || obj(b) && (b.paneId === undefined || id(b.paneId)) && (b.text === undefined || text(b.text)) && (b.limit === undefined || Number.isInteger(b.limit) && Number(b.limit) >= 0)); break
    case 'historyResponse': case 'getRun': valid = project(a) && id(b); break
    case 'listRuns': valid = project(a); break
    case 'describeVariables': valid = project(a) && nullableId(b) && nullableId(c) && Array.isArray(d) && d.length <= 200 && d.every(id); break
    case 'saveFile': valid = saveFile(a); break
    case 'saveTabs': valid = project(a) && openTabs(b); break
    case 'parseCurl': valid = text(a); break
    case 'snippet': valid = project(a) && request(b) && nullableId(c) && ['curl', 'fetch', 'csharp', 'python', 'http'].includes(String(d)) && typeof e === 'boolean'; break
    case 'importFrom': valid = project(a) && ['postman-collection', 'postman-environment', 'postman-dump', 'curl', 'openapi', 'dothttp', 'insomnia', 'bruno', 'har'].includes(String(b)) && obj(c) && (text(c.text) || text(c.file) && isAbsolute(c.file)); break
    case 'exportCollection': valid = project(a) && id(b) && text(c) && isAbsolute(c); break
    case 'pickFile': valid = ['import', 'export', 'body', 'data'].includes(String(a)); break
    case 'startRun': valid = run(a); break
    case 'stopRun': case 'wsClose': valid = id(a); break
    case 'saveMock': valid = project(a) && mock(b); break
    case 'wsConnect': valid = project(a) && request(b) && nullableId(c); break
    case 'wsSend': valid = id(a) && text(b); break
    case 'answerApproval': valid = id(a) && ['allow', 'deny', 'always-env'].includes(String(b)); break
    case 'saveSettings': valid = settings(a); break
  }
  if (!valid) throw new Error('Invalid HTTP request')
}

import { Worker } from 'node:worker_threads'
import type { HttpRequest, HttpResponse, ScriptLog, SendResult, TestResult } from '../../shared/http/types'
import { SANDBOX_RUNTIME } from './scriptsRuntime'

export interface ScriptInput {
  request: HttpRequest
  response?: HttpResponse
  phase: 'pre' | 'post'
  variables: Record<string, string>
  environment: Record<string, string>
  collection: Record<string, string>
  globals: Record<string, string>
}
export interface ScriptOutput extends Omit<ScriptInput, 'response' | 'phase'> { tests: TestResult[]; logs: ScriptLog[] }

function filePaths(request: HttpRequest): string[] {
  if (request.body.type === 'binary') return [request.body.file]
  if (request.body.type === 'form') return request.body.fields.filter(field => field.type === 'file').map(field => field.value)
  return []
}

function validateOutput(output: ScriptOutput, original: HttpRequest): ScriptOutput {
  const allowedFiles = new Set(filePaths(original))
  if (filePaths(output.request).some(file => !allowedFiles.has(file))) throw new Error('Scripts cannot introduce filesystem file paths')
  return output
}

/** Uses JSON only across the VM boundary; passing even one host callback would expose its constructor. */
const WORKER_SOURCE = `
const { parentPort, workerData } = require('node:worker_threads');
const vm = require('node:vm');
const context = vm.createContext(Object.create(null), { codeGeneration: { strings: false, wasm: false }, microtaskMode: 'afterEvaluate' });
const evaluate = source => vm.runInContext(source, context, { timeout: 4900 });
try {
  evaluate('globalThis.__input = JSON.parse(' + JSON.stringify(JSON.stringify(workerData.input)) + ')');
  evaluate(${JSON.stringify(SANDBOX_RUNTIME)});
  evaluate(workerData.script);
} catch (error) { parentPort.postMessage({type:'error',message:String(error.message || error)}); process.exit(); }
let completed = false;
function poll() {
  if (completed) return;
  try {
    const state = JSON.parse(evaluate('JSON.stringify(__drain())'));
    for (const job of state.queue) parentPort.postMessage({type:'request',...job});
    if (state.pending === 0) { completed = true; parentPort.postMessage({type:'done',value:JSON.parse(evaluate('JSON.stringify(__result())'))}); }
  } catch (error) { completed = true; parentPort.postMessage({type:'error',message:String(error.message || error)}); }
}
parentPort.on('message', message => {
  try { evaluate('__reply(' + Number(message.id) + ', JSON.parse(' + JSON.stringify(JSON.stringify(message.result)) + '))'); poll(); }
  catch (error) { parentPort.postMessage({type:'error',message:String(error.message || error)}); }
});
setInterval(poll, 5);
poll();
`

/** Normalize Postman's smaller Request shape before handing it to the approved engine path. */
export function scriptRequest(value: unknown, original: HttpRequest): HttpRequest {
  if (typeof value === 'string') return { ...original, id: crypto.randomUUID(), url: value, method: 'GET', params: [], headers: [], auth: { type: 'none' }, body: { type: 'none' }, scripts: { preRequest: '', postResponse: '' } }
  if (!value || typeof value !== 'object') throw new Error('pm.sendRequest expects a URL or request object')
  const item = value as Record<string, unknown>
  const url = typeof item.url === 'string' ? item.url : item.url && typeof item.url === 'object' ? String((item.url as { raw?: unknown }).raw ?? '') : ''
  if (!url) throw new Error('pm.sendRequest requires a URL')
  const rawHeaders = item.header ?? item.headers ?? []
  const headers = Array.isArray(rawHeaders) ? rawHeaders.map(row => ({ key: String(row.key), value: String(row.value), enabled: row.disabled !== true })) : Object.entries(rawHeaders).map(([key, value]) => ({ key, value: String(value), enabled: true }))
  const body = item.body as { mode?: string; raw?: string; type?: string } | undefined
  if (body?.type === 'binary' || body?.type === 'form' || body?.mode === 'file' || body?.mode === 'formdata') throw new Error('Script requests cannot access filesystem files')
  const method = String(item.method ?? 'GET').toUpperCase()
  if (!['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS'].includes(method)) throw new Error('Unsupported pm.sendRequest method')
  return { ...original, id: crypto.randomUUID(), url, method: method as HttpRequest['method'], headers, params: [], auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, body: body?.mode === 'raw' ? { type: 'raw', language: 'text', text: body.raw ?? '' } : body?.type ? body as HttpRequest['body'] : { type: 'none' } }
}

export async function runScript(script: string, input: ScriptInput, sendRequest: (request: HttpRequest) => Promise<SendResult>): Promise<ScriptOutput> {
  return new Promise((resolve, reject) => {
    const worker = new Worker(WORKER_SOURCE, { eval: true, workerData: { script, input }, resourceLimits: { maxOldGenerationSizeMb: 48, maxYoungGenerationSizeMb: 16, stackSizeMb: 2 } })
    let settled = false
    const finish = (error?: Error, result?: ScriptOutput) => {
      if (settled) return
      settled = true
      clearTimeout(timeout)
      void worker.terminate()
      if (error) reject(error)
      else resolve(result!)
    }
    const timeout = setTimeout(() => finish(new Error('Script timed out after 5 seconds')), 5000)
    worker.on('error', error => finish(error))
    worker.on('exit', code => { if (!settled) finish(new Error(`Script worker exited (${code})`)) })
    worker.on('message', async message => {
      if (settled) return
      if (message.type === 'done') {
        try { finish(undefined, validateOutput(message.value, input.request)) }
        catch (error) { finish(error instanceof Error ? error : new Error(String(error))) }
      }
      if (message.type === 'error') finish(new Error(message.message))
      if (message.type === 'request') {
        let result: SendResult
        try { result = await sendRequest(scriptRequest(message.value, input.request)) }
        catch (error) { result = { ok: false, code: 'script_error', message: error instanceof Error ? error.message : String(error), logs: [] } }
        if (!settled) worker.postMessage({ id: message.id, result })
      }
    })
  })
}

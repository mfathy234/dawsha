import type { SendFailureCode } from '../../shared/http/types'

export interface ErrorHintInput {
  code: SendFailureCode
  resolvedUrl: string
  unresolved: string[]
  usesVariables: boolean
  environmentName: string | null
  timeoutMs: number
}

const VARIABLE = /\{\{\s*([^{}]+?)\s*\}\}/g
const DEFAULT_PORTS: Record<string, string> = { 'http:': '80', 'https:': '443', 'ws:': '80', 'wss:': '443' }

export const variableNames = (text: string): string[] => [...text.matchAll(VARIABLE)].map(match => match[1])

export const unresolvedNames = (texts: string[]): string[] => [...new Set(texts.flatMap(variableNames))]

export const usesVariables = (texts: string[]): boolean => texts.some(text => variableNames(text).length > 0)

function target(url: string): { host: string; port: string } | null {
  try {
    const parsed = new URL(url)
    return { host: parsed.hostname, port: parsed.port || DEFAULT_PORTS[parsed.protocol] || '' }
  } catch { return null }
}

const seconds = (ms: number): string => `${Number((ms / 1000).toFixed(1))}`

function environmentLine(input: ErrorHintInput): string {
  if (!input.usesVariables) return ''
  return input.environmentName ? ` The active environment is ${input.environmentName}.` : ' No environment is selected.'
}

export function errorHint(input: ErrorHintInput): string {
  if (input.code === 'cancelled') return ''
  if (input.unresolved.length > 0) {
    const names = input.unresolved.map(name => `{{${name}}}`).join(', ')
    const where = input.environmentName ? `the ${input.environmentName} environment, the globals or the collection` : 'any environment, the globals or the collection (no environment is selected)'
    return `${names} ${input.unresolved.length === 1 ? 'is' : 'are'} not defined in ${where}.`
  }
  const place = target(input.resolvedUrl)
  const env = environmentLine(input)
  if (input.code === 'connection_refused') return `${place ? `Nothing is answering on ${place.host}${place.port ? `:${place.port}` : ''}.` : 'Nothing is answering at that address.'} Is the API running?${env}`
  if (input.code === 'dns') return `${place ? `Could not find ${place.host}.` : 'Could not find that host.'} Check the spelling and your network.${env}`
  if (input.code === 'tls') return `The server's certificate was not accepted${place ? ` for ${place.host}` : ''}. If you trust it, turn off Verify SSL certificates in this request's Settings tab.${env}`
  if (input.code === 'timeout') return `No answer after ${seconds(input.timeoutMs)} s. Raise the Timeout in this request's Settings tab if the server is slow.${env}`
  return `Open the console for the full exchange.${env}`
}

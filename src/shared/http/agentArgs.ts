export interface HttpAgentAction {
  kind: 'list' | 'envs' | 'run' | 'send' | 'last' | 'runner' | 'mock'
  target: string
  environment?: string
  variables: Record<string, string>
  headers: string[]
  data?: string
  dataFile?: string
  iterations: number
  count: number
  mockAction?: 'start' | 'stop' | 'list'
}

type Parse = { ok: true; action: HttpAgentAction } | { ok: false; error: string }
const fail = (error: string): Parse => ({ ok: false, error })

export function parseHttpArgs(args: string[]): Parse {
  const [kind, ...rest] = args
  if (!['list', 'envs', 'run', 'send', 'last', 'runner', 'mock'].includes(kind)) return fail('Use http list|envs|run|send|last|runner|mock.')
  const action: HttpAgentAction = { kind: kind as HttpAgentAction['kind'], target: '', variables: {}, headers: [], iterations: 1, count: 1 }
  const positional: string[] = []
  const variables = new Map<string, string>()
  for (let i = 0; i < rest.length; i += 1) {
    const arg = rest[i]
    if (!arg.startsWith('--')) { positional.push(arg); continue }
    const [key, inline] = arg.split(/=(.*)/s, 2)
    if (!['--env', '--var', '--header', '--data', '--iterations'].includes(key)) return fail(`Unknown HTTP option '${key}'.`)
    const value = inline ?? rest[++i]
    if (value === undefined || value.startsWith('--')) return fail(`${key} needs a value.`)
    if (key === '--env') action.environment = value
    if (key === '--header') action.headers.push(value)
    if (key === '--data') {
      if (kind === 'runner') action.dataFile = value
      else action.data = value
    }
    if (key === '--iterations') action.iterations = Number(value)
    if (key === '--var') {
      const at = value.indexOf('=')
      if (at < 1) return fail('--var needs key=value.')
      variables.set(value.slice(0, at), value.slice(at + 1))
    }
  }
  action.variables = Object.fromEntries(variables)
  if (!Number.isInteger(action.iterations) || action.iterations < 1 || action.iterations > 10_000) return fail('Iterations must be from 1 to 10000.')
  if (kind === 'mock') {
    const [sub, target, ...extra] = positional
    if (!['start', 'stop', 'list'].includes(sub) || extra.length > 0) return fail('Use http mock start|stop <id>, or http mock list.')
    action.mockAction = sub as HttpAgentAction['mockAction']
    action.target = target ?? ''
    if (sub !== 'list' && !target) return fail(`http mock ${sub} needs a mock id.`)
  } else if (kind === 'last') {
    action.count = positional.length ? Number(positional[0]) : 1
    if (positional.length > 1 || !Number.isInteger(action.count) || action.count < 1 || action.count > 100) return fail('http last accepts a count from 1 to 100.')
  } else if (kind === 'list' || kind === 'envs') {
    if (positional.length) return fail(`http ${kind} takes no arguments.`)
  } else {
    action.target = positional.join(' ')
    if (!action.target) return fail(`http ${kind} needs a ${kind === 'send' ? 'curl command or METHOD URL' : 'saved path'}.`)
  }
  return { ok: true, action }
}

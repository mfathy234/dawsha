export interface TrustRequest {
  configId: string
  name: string
  command: string
  args: string
  cwd: string
  env: Record<string, string>
  reason: 'new' | 'changed'
  hash: string
}

export interface TrustText {
  title: string
  body: string
  confirmLabel: string
  lines: Array<{ label: string; value: string }>
}

export function trustText(request: TrustRequest): TrustText {
  const since = request.reason === 'changed' ? 'It has changed since you last trusted it.' : 'You have not run it in this project before.'
  const env = Object.entries(request.env).map(([key, value]) => `${key}=${value}`)
  return {
    title: `Run ${request.name}?`,
    body: `${request.name} comes from .dawsha/run.json in this project, which is shared with everyone who clones it. ${since} Check what it will run before you continue.`,
    confirmLabel: `Trust and run ${request.name}`,
    lines: [
      { label: 'Command', value: [request.command, request.args].filter(Boolean).join(' ') },
      { label: 'Working folder', value: request.cwd || '.' },
      { label: 'Environment', value: env.length ? env.join('\n') : 'None' }
    ]
  }
}

import { evaluateRegex } from '../../shared/devTools'

export interface RegexJob {
  pattern: string
  flags: string
  input: string
  replacement?: string
}

self.onmessage = (event: MessageEvent<RegexJob>) => {
  const { pattern, flags, input, replacement } = event.data
  self.postMessage(evaluateRegex(pattern, flags, input, replacement))
}

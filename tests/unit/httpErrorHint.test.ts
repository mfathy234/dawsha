import { describe, expect, it } from 'vitest'
import { errorHint, unresolvedNames, usesVariables, type ErrorHintInput } from '../../src/renderer/http/errorHint'

const input = (patch: Partial<ErrorHintInput>): ErrorHintInput => ({ code: 'other', resolvedUrl: 'http://localhost:5000/api', unresolved: [], usesVariables: false, environmentName: 'Dev', timeoutMs: 30_000, ...patch })

describe('HTTP error hints', () => {
  it('names the host and port for a refused connection and leaves out the environment when no variable is used', () => {
    expect(errorHint(input({ code: 'connection_refused' }))).toBe('Nothing is answering on localhost:5000. Is the API running?')
  })
  it('uses the default port and mentions the environment only when variables are used', () => {
    expect(errorHint(input({ code: 'connection_refused', resolvedUrl: 'https://api.test/x', usesVariables: true }))).toBe('Nothing is answering on api.test:443. Is the API running? The active environment is Dev.')
    expect(errorHint(input({ code: 'dns', resolvedUrl: 'https://nope.invalid', usesVariables: true, environmentName: null }))).toBe('Could not find nope.invalid. Check the spelling and your network. No environment is selected.')
  })
  it('points a certificate failure at the request SSL setting', () => {
    expect(errorHint(input({ code: 'tls', resolvedUrl: 'https://self.signed:8443' }))).toContain('Verify SSL certificates in this request\'s Settings tab')
  })
  it('states the timeout in seconds and points at the Settings timeout', () => {
    expect(errorHint(input({ code: 'timeout', timeoutMs: 1500 }))).toBe('No answer after 1.5 s. Raise the Timeout in this request\'s Settings tab if the server is slow.')
  })
  it('names every undefined variable first, whatever the failure code', () => {
    expect(errorHint(input({ code: 'dns', unresolved: ['baseUrl', 'token'], usesVariables: true }))).toBe('{{baseUrl}}, {{token}} are not defined in the Dev environment, the globals or the collection.')
    expect(errorHint(input({ code: 'bad_request', unresolved: ['baseUrl'], environmentName: null }))).toContain('(no environment is selected)')
  })
  it('falls back to the console for other failures and says nothing for a cancel', () => {
    expect(errorHint(input({ code: 'other' }))).toBe('Open the console for the full exchange.')
    expect(errorHint(input({ code: 'cancelled' }))).toBe('')
  })
  it('finds variables in text', () => {
    expect(unresolvedNames(['{{ a }}/x', 'b {{a}} {{c}}'])).toEqual(['a', 'c'])
    expect(usesVariables(['plain', 'x {{y}}'])).toBe(true)
    expect(usesVariables(['plain'])).toBe(false)
  })
})

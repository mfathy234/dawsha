import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { BuildProblem } from '../../src/shared/debug'
import { trustText } from '../../src/renderer/files/debug/trustText'
import { allBuildProblems, buildProblemsOf, onBuildProblems, reportBuildProblems } from '../../src/renderer/files/debug/problemsBridge'

const request = { configId: 'run.json#Seed', name: 'Seed demo data', command: 'node', args: 'seed.js --count 50', cwd: 'tools/seed', env: { MODE: 'dev', TOKEN: 'a=b' }, reason: 'new' as const, hash: 'abc' }
const problem = (message: string): BuildProblem => ({ file: 'src/A.cs', line: 3, column: 5, severity: 'error', code: 'CS1002', message })

describe('trust dialog text', () => {
  it('shows the exact command, folder and every variable, and names the configuration on the button', () => {
    const text = trustText(request)
    expect(text.confirmLabel).toBe('Trust and run Seed demo data')
    expect(text.lines).toEqual([
      { label: 'Command', value: 'node seed.js --count 50' },
      { label: 'Working folder', value: 'tools/seed' },
      { label: 'Environment', value: 'MODE=dev\nTOKEN=a=b' }
    ])
    expect(text.body).toContain('.dawsha/run.json')
    expect(text.body).toContain('not run it in this project before')
  })

  it('says it changed when the saved command differs from the trusted one', () => {
    const text = trustText({ ...request, reason: 'changed', env: {}, args: '', cwd: '' })
    expect(text.body).toContain('changed since you last trusted')
    expect(text.lines[0].value).toBe('node')
    expect(text.lines[1].value).toBe('.')
    expect(text.lines[2].value).toBe('None')
  })
})

describe('build problems bridge', () => {
  beforeEach(() => reportBuildProblems('c1', []))

  it('keeps the latest list per configuration and replaces it whole', () => {
    reportBuildProblems('c1', [problem('one'), problem('two')])
    reportBuildProblems('c1', [problem('three')])
    expect(buildProblemsOf('c1').map((item) => item.message)).toEqual(['three'])
    expect(allBuildProblems().has('c2')).toBe(false)
  })

  it('clears with an empty list and tells listeners', () => {
    const seen = vi.fn()
    const off = onBuildProblems(seen)
    reportBuildProblems('c1', [problem('x')])
    reportBuildProblems('c1', [])
    off()
    reportBuildProblems('c1', [problem('y')])
    expect(seen).toHaveBeenCalledTimes(2)
    expect(seen.mock.calls[1]).toEqual(['c1', []])
    expect(buildProblemsOf('c1')).toHaveLength(1)
  })
})

import { expect, it } from 'vitest'
import { filterShellOutput } from '../../src/renderer/shellBlocks'

it('keeps complete blocks for command matches and empty searches', () => {
  expect(filterShellOutput('npm test', 'one\ntwo', ' TEST ')).toBe('one\ntwo')
  expect(filterShellOutput('pwd', 'folder', ' ')).toBe('folder')
  expect(filterShellOutput('cd dir', '', 'cd')).toBe('')
})

it('matches literal output text case-insensitively, preserving matching lines', () => {
  expect(filterShellOutput('run', 'a.b\naXb\n  A.B!', 'a.b')).toBe('a.b\n  A.B!')
  expect(filterShellOutput('run', 'done', 'error')).toBeNull()
})

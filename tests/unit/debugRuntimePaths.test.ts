import { describe, expect, it } from 'vitest'
import { relativeToFolder, repoPath, runtime } from '../../src/renderer/files/debug/runtime'

const hostFor = (prefix: string) => ({ prefix: () => prefix }) as never

describe('debug paths in a project inside a repository', () => {
  it('converts a repository path to the project path and back', () => {
    runtime.host = hostFor('packages/web')
    expect(relativeToFolder('packages/web/src/a.ts')).toBe('src/a.ts')
    expect(repoPath('src/a.ts')).toBe('packages/web/src/a.ts')
    expect(relativeToFolder('packages/webapp/src/a.ts')).toBe('packages/webapp/src/a.ts')
  })

  it('leaves paths alone when the project is the repository root', () => {
    runtime.host = hostFor('')
    expect(relativeToFolder('src/a.ts')).toBe('src/a.ts')
    expect(repoPath('src/a.ts')).toBe('src/a.ts')
  })
})

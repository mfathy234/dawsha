import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { createEntry, moveEntry } from '../../src/main/explorer/fileOps'
import { capPaths, listProject, probePaths } from '../../src/main/explorer/listing'

let root = ''
const git = (...args: string[]): void => {
  execFileSync('git', ['-c', 'user.name=T', '-c', 'user.email=t@example.invalid', ...args], { cwd: root, stdio: 'ignore' })
}

beforeEach(() => {
  root = realpathSync.native(mkdtempSync(join(tmpdir(), 'dawsha-explorer-')))
  mkdirSync(join(root, 'src'))
  writeFileSync(join(root, 'src', 'a.ts'), 'a')
  writeFileSync(join(root, 'top.txt'), 'top')
})

afterEach(() => {
  root = ''
})

const caseSensitive = process.platform !== 'win32' && process.platform !== 'darwin'

describe('createEntry', () => {
  it('creates a file and a folder', async () => {
    expect(await createEntry(root, 'src/new.ts', 'file')).toEqual({ ok: true })
    expect(await createEntry(root, 'src/inner', 'folder')).toEqual({ ok: true })
    expect(readFileSync(join(root, 'src', 'new.ts'), 'utf8')).toBe('')
    expect(existsSync(join(root, 'src', 'inner'))).toBe(true)
  })

  it('refuses a name that exists, ignoring case where the file system does', async () => {
    expect(await createEntry(root, 'src/a.ts', 'file')).toMatchObject({ ok: false })
    expect(await createEntry(root, 'src/A.TS', 'file')).toMatchObject({ ok: caseSensitive })
    expect(readFileSync(join(root, 'src', 'a.ts'), 'utf8')).toBe('a')
  })

  it('refuses paths that leave the checkout or touch Git metadata', async () => {
    for (const path of ['../x.ts', 'src/../../x.ts', '/abs.ts', 'C:/x.ts', 'src\\x.ts', '.git/hooks/x', 'src/.git', '', 'src//x.ts', 'src/CON', 'src/a.']) {
      expect(await createEntry(root, path, 'file'), path).toMatchObject({ ok: false })
    }
  })

  it('refuses a missing parent folder and a file as parent', async () => {
    expect(await createEntry(root, 'nope/x.ts', 'file')).toMatchObject({ ok: false })
    expect(await createEntry(root, 'top.txt/x.ts', 'file')).toMatchObject({ ok: false })
  })

  it('refuses to create inside a symbolic link', async () => {
    const outside = realpathSync.native(mkdtempSync(join(tmpdir(), 'dawsha-explorer-out-')))
    try {
      symlinkSync(outside, join(root, 'link'), 'junction')
    } catch {
      return
    }
    expect(await createEntry(root, 'link/x.ts', 'file')).toMatchObject({ ok: false })
    expect(existsSync(join(outside, 'x.ts'))).toBe(false)
  })

  it('refuses an unknown kind', async () => {
    expect(await createEntry(root, 'x', 'socket')).toMatchObject({ ok: false })
  })
})

describe('moveEntry', () => {
  it('renames a file and moves it into a folder', async () => {
    expect(await moveEntry(root, 'top.txt', 'renamed.txt')).toEqual({ ok: true })
    expect(await moveEntry(root, 'renamed.txt', 'src/renamed.txt')).toEqual({ ok: true })
    expect(readFileSync(join(root, 'src', 'renamed.txt'), 'utf8')).toBe('top')
    expect(existsSync(join(root, 'top.txt'))).toBe(false)
  })

  it('moves a folder with its contents', async () => {
    mkdirSync(join(root, 'dest'))
    expect(await moveEntry(root, 'src', 'dest/src')).toEqual({ ok: true })
    expect(readFileSync(join(root, 'dest', 'src', 'a.ts'), 'utf8')).toBe('a')
  })

  it('refuses to overwrite, even with a different case where the file system ignores it', async () => {
    writeFileSync(join(root, 'other.txt'), 'other')
    expect(await moveEntry(root, 'top.txt', 'other.txt')).toMatchObject({ ok: false })
    if (caseSensitive) return
    expect(await moveEntry(root, 'top.txt', 'OTHER.txt')).toMatchObject({ ok: false })
    expect(readFileSync(join(root, 'other.txt'), 'utf8')).toBe('other')
    expect(readFileSync(join(root, 'top.txt'), 'utf8')).toBe('top')
  })

  it('refuses a folder into itself and a missing source', async () => {
    expect(await moveEntry(root, 'src', 'src/deeper/src')).toMatchObject({ ok: false })
    expect(await moveEntry(root, 'ghost.ts', 'x.ts')).toMatchObject({ ok: false })
  })

  it('allows a change of case alone', async () => {
    expect(await moveEntry(root, 'top.txt', 'Top.txt')).toEqual({ ok: true })
    expect(readFileSync(join(root, 'Top.txt'), 'utf8')).toBe('top')
  })

  it('refuses paths outside the checkout and Git metadata', async () => {
    expect(await moveEntry(root, '../x', 'y')).toMatchObject({ ok: false })
    expect(await moveEntry(root, 'top.txt', '../out.txt')).toMatchObject({ ok: false })
    expect(await moveEntry(root, 'top.txt', '.git/x')).toMatchObject({ ok: false })
    expect(await moveEntry(root, 'top.txt', 'a/b\\c')).toMatchObject({ ok: false })
  })

  it('refuses to move a link or something through one', async () => {
    const outside = realpathSync.native(mkdtempSync(join(tmpdir(), 'dawsha-explorer-out-')))
    writeFileSync(join(outside, 'f.txt'), 'f')
    try {
      symlinkSync(outside, join(root, 'link'), 'junction')
    } catch {
      return
    }
    expect(await moveEntry(root, 'link/f.txt', 'f.txt')).toMatchObject({ ok: false })
    expect(await moveEntry(root, 'link', 'link2')).toMatchObject({ ok: false })
    expect(existsSync(join(outside, 'f.txt'))).toBe(true)
  })
})

describe('listProject and probePaths', () => {
  const makeRepo = (): void => {
    git('init', '-q', '-b', 'main')
    writeFileSync(join(root, '.gitignore'), '.env\nlogs/\nnode_modules/\n*.tmp\n')
    writeFileSync(join(root, '.env'), 'SECRET=1')
    mkdirSync(join(root, 'logs'))
    writeFileSync(join(root, 'logs', 'a.log'), 'x')
    mkdirSync(join(root, 'node_modules', 'pkg'), { recursive: true })
    writeFileSync(join(root, 'node_modules', 'pkg', 'i.js'), 'x')
    writeFileSync(join(root, 'scratch.tmp'), 'x')
    git('add', 'src', 'top.txt', '.gitignore')
    git('commit', '-q', '-m', 'seed')
  }

  it('leaves ignored files out unless asked, and never lists node_modules', async () => {
    makeRepo()
    const plain = await listProject(root, false)
    expect(plain).toMatchObject({ ok: true, ignored: [], ignoredMore: 0 })
    if (!plain.ok) return
    expect(plain.files).toEqual(['.gitignore', 'src/a.ts', 'top.txt'])
    const shown = await listProject(root, true)
    expect(shown.ok && shown.ignored.sort()).toEqual(['.env', 'logs/a.log', 'scratch.tmp'])
  })

  it('probes what exists, what is gone and what git ignores', async () => {
    makeRepo()
    const result = await probePaths(root, ['src/a.ts', 'src/gone.ts', '.env', 'src'])
    expect(result).toMatchObject({ ok: true })
    if (!result.ok) return
    const byPath = Object.fromEntries(result.entries.map((entry) => [entry.path, entry]))
    expect(byPath['src/a.ts']).toMatchObject({ kind: 'file', ignored: false })
    expect(byPath['src/gone.ts']).toMatchObject({ kind: null })
    expect(byPath['.env']).toMatchObject({ kind: 'file', ignored: true })
    expect(byPath.src).toMatchObject({ kind: 'folder' })
  })

  it('works in a folder that is not a repository', async () => {
    const result = await probePaths(root, ['top.txt'])
    expect(result).toEqual({ ok: true, entries: [{ path: 'top.txt', kind: 'file', ignored: false }] })
    expect(await listProject(root, true)).toMatchObject({ ok: true, repo: false, files: ['src/a.ts', 'top.txt'] })
  })

  it('refuses a bad request and skips paths that leave the folder', async () => {
    expect(await probePaths(root, 'x')).toMatchObject({ ok: false })
    expect(await probePaths(root, Array.from({ length: 501 }, () => 'a'))).toMatchObject({ ok: false })
    expect(await probePaths(root, ['../x', '.git/config'])).toEqual({ ok: true, entries: [] })
  })
})

describe('capPaths', () => {
  it('keeps everything that fits and reports what was dropped', () => {
    expect(capPaths(['a', 'b'], 1000)).toEqual({ kept: ['a', 'b'], dropped: 0 })
    const many = Array.from({ length: 100 }, (_, at) => `file${at}.ts`)
    const capped = capPaths(many, 500)
    expect(capped.kept.length + capped.dropped).toBe(100)
    expect(capped.dropped).toBeGreaterThan(0)
  })
})

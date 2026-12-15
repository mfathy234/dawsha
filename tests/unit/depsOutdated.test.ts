import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { agoText, bumpKind, checkCommand, detectProjects, displayCommand, namesOf, parseDotnetOutdated, parseNpmOutdated, parseOutdated, parsePipOutdated, parseYarnOutdated, requirementNames, safePackage, updateCommands } from '../../src/shared/depsOutdated'

const fixture = (name: string): string => readFileSync(join(__dirname, 'fixtures', 'deps', name), 'utf8')

describe('bumpKind', () => {
  it('compares the numeric parts', () => {
    expect(bumpKind('19.2.4', '20.0.1')).toBe('major')
    expect(bumpKind('5.7.2', '5.8.3')).toBe('minor')
    expect(bumpKind('7.8.1', '7.8.2')).toBe('patch')
    expect(bumpKind('^1.2.3', '1.2.3')).toBe('other')
    expect(bumpKind(null, '1.0.0')).toBe('other')
    expect(bumpKind('1.0.0', 'latest')).toBe('other')
    expect(bumpKind('2.28', '2.32.3.post1')).toBe('minor')
  })
})

describe('parsers', () => {
  it('parses npm outdated, including array entries and a package that is not installed', () => {
    const rows = parseNpmOutdated(fixture('npm-outdated.json'))
    expect(rows.map((row) => row.name)).toEqual(['@angular/core', 'left-pad', 'rxjs', 'typescript'])
    expect(rows[0]).toEqual({ name: '@angular/core', current: '19.2.4', wanted: '19.2.9', latest: '20.0.1', change: 'major' })
    expect(rows[1]).toMatchObject({ current: null, change: 'other' })
    expect(rows[3]).toMatchObject({ latest: '5.8.3', change: 'minor' })
  })

  it('treats empty or broken npm output as nothing outdated', () => {
    expect(parseNpmOutdated('')).toEqual([])
    expect(parseNpmOutdated('npm ERR! network')).toEqual([])
    expect(parseNpmOutdated('[]')).toEqual([])
  })

  it('parses the yarn table out of its line-per-object output', () => {
    expect(parseYarnOutdated(fixture('yarn-outdated.txt'))).toEqual([
      { name: 'vite', current: '6.1.0', wanted: '6.1.3', latest: '6.1.3', change: 'patch' },
      { name: 'zod', current: '3.22.4', wanted: '3.22.5', latest: '4.0.0', change: 'major' }
    ])
  })

  it('parses dotnet rows once per package, skipping the ones already current', () => {
    const rows = parseDotnetOutdated(fixture('dotnet-outdated.txt'))
    expect(rows.map((row) => row.name)).toEqual(['Newtonsoft.Json', 'Serilog.AspNetCore', 'System.Text.Json'])
    expect(rows[0]).toEqual({ name: 'Newtonsoft.Json', current: '12.0.1', wanted: '13.0.3', latest: '13.0.3', change: 'major' })
    expect(rows[2]).toMatchObject({ current: '6.0.0', latest: '8.0.4', change: 'major' })
  })

  it('parses pip and keeps only the packages a requirements file names', () => {
    expect(parsePipOutdated(fixture('pip-outdated.json'))).toHaveLength(3)
    const only = requirementNames('# deps\nrequests==2.28.0  # pinned\ndjango>=4.2\n-r other.txt\n')
    expect([...only].sort()).toEqual(['django', 'requests'])
    expect(parsePipOutdated(fixture('pip-outdated.json'), only).map((row) => row.name)).toEqual(['Django', 'requests'])
    expect(parsePipOutdated('nope')).toEqual([])
  })

  it('routes by manager', () => {
    expect(parseOutdated('pnpm', fixture('npm-outdated.json'))).toHaveLength(4)
    expect(parseOutdated('dotnet', fixture('dotnet-outdated.txt'))).toHaveLength(3)
  })
})

describe('commands', () => {
  it('builds the check command for each manager', () => {
    expect(checkCommand('npm', 'package.json')).toEqual({ program: 'npm', args: ['outdated', '--json'] })
    expect(checkCommand('dotnet', 'src/App.csproj').args).toEqual(['list', 'src/App.csproj', 'package', '--outdated'])
    expect(checkCommand('pip', 'requirements.txt').program).toBe('python')
  })

  it('builds one update command for npm, pnpm, yarn and pip, and one per package for dotnet', () => {
    const targets = [{ name: '@angular/core', version: '20.0.1' }, { name: 'rxjs', version: '7.8.2' }]
    expect(displayCommand(updateCommands('npm', 'package.json', targets)[0])).toBe('npm install @angular/core@20.0.1 rxjs@7.8.2')
    expect(displayCommand(updateCommands('pnpm', 'package.json', targets)[0])).toBe('pnpm update @angular/core@20.0.1 rxjs@7.8.2')
    expect(displayCommand(updateCommands('yarn', 'package.json', targets)[0])).toBe('yarn upgrade @angular/core@20.0.1 rxjs@7.8.2')
    expect(updateCommands('dotnet', 'Api/Api.csproj', [{ name: 'Serilog', version: '4.0.0' }, { name: 'Dapper', version: '2.1.35' }]).map(displayCommand)).toEqual([
      'dotnet add Api/Api.csproj package Serilog --version 4.0.0',
      'dotnet add Api/Api.csproj package Dapper --version 2.1.35'
    ])
    expect(displayCommand(updateCommands('pip', 'requirements.txt', [{ name: 'requests', version: '2.32.3' }])[0])).toBe('python -m pip install --upgrade requests==2.32.3')
    expect(updateCommands('npm', 'package.json', [])).toEqual([])
  })

  it('refuses names and versions that could be read as options or shell syntax', () => {
    for (const bad of [{ name: '--global', version: '1.0.0' }, { name: 'a;rm -rf', version: '1.0.0' }, { name: 'a&b', version: '1.0.0' }, { name: 'ok', version: '1.0.0 && calc' }, { name: 'ok', version: '-1' }, { name: '', version: '1' }]) {
      expect(() => updateCommands('npm', 'package.json', [bad])).toThrow()
    }
    expect(safePackage('npm', '@scope/pkg', '1.0.0-beta.1')).toBe(true)
    expect(safePackage('dotnet', 'Microsoft.Extensions.Logging', '8.0.0')).toBe(true)
  })
})

describe('detectProjects', () => {
  it('finds a project per manifest and picks the manager from the lock file', () => {
    const projects = detectProjects(['package.json', 'pnpm-lock.yaml', 'web/package.json', 'web/yarn.lock', 'api/package.json', 'src/Api/Api.csproj', 'py/requirements.txt', 'py/pyproject.toml', 'tools/pyproject.toml', 'readme.md'])
    expect(projects.map((project) => [project.manager, project.file])).toEqual([
      ['dotnet', 'src/Api/Api.csproj'],
      ['pnpm', 'package.json'],
      ['npm', 'api/package.json'],
      ['pip', 'py/requirements.txt'],
      ['pip', 'tools/pyproject.toml'],
      ['yarn', 'web/package.json']
    ].sort((a, b) => projects.findIndex((p) => p.file === a[1]) - projects.findIndex((p) => p.file === b[1])))
    expect(projects.find((project) => project.file === 'package.json')).toMatchObject({ dir: '', label: 'package.json' })
  })

  it('caps the number of projects', () => {
    expect(detectProjects(Array.from({ length: 30 }, (_, i) => `p${i}/package.json`), 5)).toHaveLength(5)
  })
})

describe('wording', () => {
  it('names packages and says how long ago a check ran', () => {
    expect(namesOf(['rxjs'])).toBe('rxjs')
    expect(namesOf(['rxjs', 'zod'])).toBe('rxjs and zod')
    expect(namesOf(['a', 'b', 'c', 'd'])).toBe('a, b and 2 more')
    expect(agoText(1000, 1000 + 30_000)).toBe('just now')
    expect(agoText(0, 5 * 60_000 + 10)).toBe('5 min ago')
  })
})

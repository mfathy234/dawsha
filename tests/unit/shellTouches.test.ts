import { describe, expect, it } from 'vitest'
import { joinPath, shellTouches } from '../../src/shared/shellTouches'

const bash = (command: string, cwd = 'E:\\app') => shellTouches(command, 'bash', cwd)
const ps = (command: string, cwd = 'E:\\app') => shellTouches(command, 'powershell', cwd)

describe('joinPath', () => {
  it('resolves . and .. against the folder', () => {
    expect(joinPath('E:/app/src', '../README.md')).toBe('E:/app/README.md')
    expect(joinPath('/home/me/app', './a/./b.ts')).toBe('/home/me/app/a/b.ts')
  })
})

describe('Bash', () => {
  it('reads the files cat, head, tail and sed -n are given, skipping option values', () => {
    expect(bash('cat src/a.ts README.md')).toEqual([{ path: 'E:/app/src/a.ts', kind: 'read' }, { path: 'E:/app/README.md', kind: 'read' }])
    expect(bash('head -n 40 src/a.ts')).toEqual([{ path: 'E:/app/src/a.ts', kind: 'read' }])
    expect(bash("sed -n '1,120p' src/b.ts")).toEqual([{ path: 'E:/app/src/b.ts', kind: 'read' }])
  })

  it('edits the files of sed -i, tee and a > or >> redirect', () => {
    expect(bash("sed -i 's/a/b/' src/a.ts")).toEqual([{ path: 'E:/app/src/a.ts', kind: 'edit' }])
    expect(bash('echo hi | tee -a log.txt')).toEqual([{ path: 'E:/app/log.txt', kind: 'edit' }])
    expect(bash('echo hi > out.txt && echo more >> out.txt')).toEqual([{ path: 'E:/app/out.txt', kind: 'edit' }])
  })

  it('follows cd, and turns Git Bash paths into Windows paths', () => {
    expect(bash('cd /e/other && cat notes.md')).toEqual([{ path: 'E:/other/notes.md', kind: 'read' }])
    expect(bash('cat /c/Users/me/x.txt')).toEqual([{ path: 'C:/Users/me/x.txt', kind: 'read' }])
  })

  it('keeps Unix paths as they are when the session is not on Windows', () => {
    expect(bash('cat /etc/hosts ../x.md', '/home/me/app')).toEqual([{ path: '/etc/hosts', kind: 'read' }, { path: '/home/me/x.md', kind: 'read' }])
  })

  it('writes the target of a heredoc but never reads its body or marker', () => {
    const command = "cat > src/new.ts <<'EOF'\nimport x from './y'\ncat secret.txt\nEOF\ncat src/new.ts"
    expect(bash(command)).toEqual([{ path: 'E:/app/src/new.ts', kind: 'edit' }, { path: 'E:/app/src/new.ts', kind: 'read' }])
    expect(bash('grep x <<< "a.txt"')).toEqual([])
  })

  it('skips what it cannot be sure of: variables, globs, substitution, descriptors and /dev/null', () => {
    expect(bash('cat $FILE src/*.ts "$(ls)" 2>&1 > /dev/null')).toEqual([])
    expect(bash('npm test 2> err.log')).toEqual([])
    expect(bash('python script.py data.csv')).toEqual([])
    expect(bash('grep -rn TODO src')).toEqual([])
  })

  it('reads through prefixes and env assignments, and honours quotes', () => {
    expect(bash('LC_ALL=C sudo cat "docs/my notes.md"')).toEqual([{ path: 'E:/app/docs/my notes.md', kind: 'read' }])
  })

  it('reads awk input files but not its program', () => {
    expect(bash("awk '{print $1}' data.txt")).toEqual([{ path: 'E:/app/data.txt', kind: 'read' }])
  })

  it('reports a file once per kind even when a command names it twice', () => {
    expect(bash('cat a.md && cat a.md')).toEqual([{ path: 'E:/app/a.md', kind: 'read' }])
  })
})

describe('PowerShell', () => {
  it('reads Get-Content and its aliases, by position or -Path, skipping parameter values', () => {
    expect(ps('Get-Content src/a.ts -TotalCount 20')).toEqual([{ path: 'E:/app/src/a.ts', kind: 'read' }])
    expect(ps('gc -Raw -Path "C:\\Users\\me\\x.json"')).toEqual([{ path: 'C:/Users/me/x.json', kind: 'read' }])
    expect(ps('Get-Content inventory-demo/data.json, inventory-demo/math.ts')).toEqual([
      { path: 'E:/app/inventory-demo/data.json', kind: 'read' },
      { path: 'E:/app/inventory-demo/math.ts', kind: 'read' }
    ])
  })

  it('edits Set-Content, Add-Content and Out-File, with only the first positional word as the path', () => {
    expect(ps('Set-Content notes.md "hello"')).toEqual([{ path: 'E:/app/notes.md', kind: 'edit' }])
    expect(ps('"x" | Out-File -FilePath out.txt -Encoding utf8')).toEqual([{ path: 'E:/app/out.txt', kind: 'edit' }])
  })

  it('creates a file with New-Item, but not a folder', () => {
    expect(ps('New-Item -ItemType File demo/a.md')).toEqual([{ path: 'E:/app/demo/a.md', kind: 'create' }])
    expect(ps('New-Item -ItemType Directory demo')).toEqual([])
  })

  it('follows Set-Location and skips here-string bodies and $null', () => {
    expect(ps("Set-Location src; Get-Content a.ts")).toEqual([{ path: 'E:/app/src/a.ts', kind: 'read' }])
    expect(ps("$t = @'\nGet-Content secret.txt\n'@\nGet-ChildItem > $null")).toEqual([])
  })

  it('reads nothing from commands it does not know', () => {
    expect(ps('Start-Sleep -Seconds 4')).toEqual([])
    expect(ps('Get-ChildItem -Force inventory-demo | Format-Table Name')).toEqual([])
  })
})

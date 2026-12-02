/**
 * Files a shell command reads or writes, for the In this chat tab. Agents often look at and change files
 * through Bash or PowerShell (cat, sed -n, sed -i, > redirects, Get-Content, Set-Content) rather than their
 * file tools, and those files belong in the inventory too.
 *
 * This is deliberately conservative: it knows a short list of commands whose file arguments are certain, and
 * skips anything it cannot read without guessing (variables, globs, command substitution, scripts). A missed
 * file is better than an invented one.
 */

export type ShellDialect = 'bash' | 'powershell'

export interface ShellTouch {
  path: string
  kind: 'read' | 'edit' | 'create'
}

interface Token {
  text: string
  /** An operator: a separator (&&, ||, ;, |, newline) or a redirect (>, >>, <, 2>, &>). */
  op?: string
}

/** Bash commands that only read the files they are given. */
const BASH_READ = new Set(['cat', 'head', 'tail', 'less', 'more', 'bat', 'nl', 'tac'])
/** head/tail/nl options whose value is the next word. */
const BASH_VALUE_FLAGS = new Set(['-n', '-c', '--lines', '--bytes', '-s', '--sleep-interval', '-w', '-b', '-v'])
const PS_READ = new Set(['get-content', 'gc', 'cat', 'type'])
const PS_WRITE = new Set(['set-content', 'sc', 'add-content', 'ac', 'out-file'])
const PS_CREATE = new Set(['new-item', 'ni'])
const PS_CD = new Set(['cd', 'set-location', 'sl', 'chdir', 'pushd'])
/** PowerShell parameters that name the file. */
const PS_PATH_PARAMS = new Set(['-path', '-literalpath', '-lp', '-pspath', '-filepath'])
/** PowerShell switches, which take no value; any other parameter takes the next word as its value. */
const PS_SWITCHES = new Set(['-raw', '-wait', '-force', '-nonewline', '-append', '-asbytestream', '-whatif', '-confirm', '-noclobber', '-passthru', '-recurse'])
/** Prefixes that run the real command after them. */
const PREFIXES = new Set(['sudo', 'time', 'command', 'env', 'nohup', 'exec', '&'])
const NULL_TARGETS = /^(?:\/dev\/(?:null|stdout|stderr|tty)|nul|\$null|&\d|-)$/i
const UNSAFE = /[$`*?{}<>|;]|:\/\//

/** Removes heredoc and here-string bodies: their text is data, not commands. */
function stripBodies(command: string, dialect: ShellDialect): string {
  if (dialect === 'powershell') return command.replace(/@(['"])\r?\n[\s\S]*?\r?\n\1@/g, '""')
  return command.replace(/<<-?\s*(['"]?)([A-Za-z_][\w-]*)\1([^\n]*)\n[\s\S]*?(?:\n[ \t]*\2[ \t]*(?=\n|$)|$)/g, (_m, _q, _tag, rest: string) => rest)
}

/** Splits a command line into words and operators, honouring quotes and escapes. */
function tokenize(command: string, dialect: ShellDialect): Token[] {
  const tokens: Token[] = []
  let word = ''
  let inWord = false
  const flush = (): void => {
    if (inWord) tokens.push({ text: word })
    word = ''
    inWord = false
  }
  for (let index = 0; index < command.length; index += 1) {
    const char = command[index]
    const next = command[index + 1] ?? ''
    if (char === "'") {
      const end = command.indexOf("'", index + 1)
      const stop = end < 0 ? command.length : end
      word += command.slice(index + 1, stop)
      inWord = true
      index = stop
      continue
    }
    if (char === '"') {
      let value = ''
      let at = index + 1
      for (; at < command.length && command[at] !== '"'; at += 1) {
        const escape = dialect === 'bash' ? '\\' : '`'
        if (command[at] === escape && at + 1 < command.length) at += 1
        value += command[at]
      }
      word += value
      inWord = true
      index = at
      continue
    }
    if (dialect === 'bash' && char === '\\' && next !== '') {
      // A backslash before a newline continues the line; before anything else it escapes it.
      if (next !== '\n') {
        word += next
        inWord = true
      }
      index += 1
      continue
    }
    if (char === '\n' || char === ';') {
      flush()
      tokens.push({ text: char, op: ';' })
      continue
    }
    if ((char === '&' && next === '&') || (char === '|' && next === '|')) {
      flush()
      tokens.push({ text: char + next, op: ';' })
      index += 1
      continue
    }
    if (char === '|') {
      flush()
      tokens.push({ text: '|', op: '|' })
      continue
    }
    if (char === '>' || char === '<' || (char === '&' && next === '>')) {
      // A redirect: an optional file descriptor digit just before it belongs to it, not to the word.
      const fd = inWord && /^\d$/.test(word) ? word : ''
      if (fd) {
        word = ''
        inWord = false
      } else flush()
      let op = char === '&' ? '&>' : char
      if (char === '&') index += 1
      if (char === '<' && next === '<') {
        // A <<< here-string, or a heredoc marker left over: what follows is text, not a file.
        while (command[index + 1] === '<') index += 1
        tokens.push({ text: '<<', op: '<<' })
        continue
      }
      if (command[index + 1] === '>' && op !== '<') {
        op += '>'
        index += 1
      }
      if (command[index + 1] === '&') {
        // >&2, 2>&1: a descriptor, not a file.
        op += '&'
        index += 1
      }
      tokens.push({ text: fd + op, op: fd + op })
      continue
    }
    if (char === ' ' || char === '\t' || char === '\r') {
      flush()
      continue
    }
    if ((char === '(' || char === ')') && !inWord) continue
    word += char
    inWord = true
  }
  flush()
  return tokens
}

/** Splits tokens into simple commands at separators and pipes. */
function commandsOf(tokens: Token[]): Token[][] {
  const out: Token[][] = [[]]
  for (const token of tokens) {
    if (token.op === ';' || token.op === '|') out.push([])
    else out[out.length - 1].push(token)
  }
  return out.filter((part) => part.length > 0)
}

const slashes = (path: string): string => path.replace(/\\/g, '/')

/** Joins a relative path onto a folder and resolves . and .. segments. */
export function joinPath(base: string, relative: string): string {
  const parts = [...slashes(base).split('/'), ...slashes(relative).split('/')]
  const out: string[] = []
  for (const [index, part] of parts.entries()) {
    if (part === '' && index > 0) continue
    if (part === '.') continue
    if (part === '..' && out.length > 1) out.pop()
    else if (part !== '..') out.push(part)
  }
  return out.join('/') || '/'
}

const isAbsolute = (path: string): boolean => /^[A-Za-z]:[\\/]/.test(path) || path.startsWith('/') || path.startsWith('\\\\')

/**
 * A word as a path to report, or null when it is not certainly one. On Windows, Git Bash's /e/dawsha/x
 * becomes E:/dawsha/x so it meets the same file the agent's file tools name.
 */
function resolvePath(word: string, cwd: string, windows: boolean): string | null {
  const text = word.trim()
  if (text === '' || text.startsWith('-') || text.startsWith('~') || UNSAFE.test(text) || NULL_TARGETS.test(text)) return null
  if (text.endsWith('/') || text.endsWith('\\') || text === '.' || text === '..' || /^\d+$/.test(text)) return null
  const msys = windows ? /^\/([A-Za-z])(\/.*)?$/.exec(text) : null
  if (msys) return `${msys[1].toUpperCase()}:${msys[2] ?? '/'}`
  if (isAbsolute(text)) return slashes(text)
  if (cwd === '') return slashes(text).replace(/^\.\//, '')
  return joinPath(cwd, text)
}

const baseName = (word: string): string => (slashes(word).split('/').pop() ?? word).toLowerCase().replace(/\.exe$/, '')

/** Reads one simple command. Returns the touches and the folder a cd moved to, if any. */
function readCommand(words: Token[], dialect: ShellDialect, cwd: string, windows: boolean): { touches: ShellTouch[]; cwd?: string } {
  const touches: ShellTouch[] = []
  const add = (word: string | undefined, kind: ShellTouch['kind']): void => {
    const path = word === undefined ? null : resolvePath(word, cwd, windows)
    if (path) touches.push({ path, kind })
  }
  // Redirects first: > and >> write their target, < reads it. Descriptor redirects (2>&1) name no file.
  const args: string[] = []
  for (let index = 0; index < words.length; index += 1) {
    const token = words[index]
    if (!token.op) {
      args.push(token.text)
      continue
    }
    const target = words[index + 1]
    if (token.op.endsWith('&') || !target || target.op) continue
    index += 1
    if (token.op === '<<') continue
    const fd = /^\d/.test(token.op) ? token.op[0] : ''
    if (token.op.includes('<')) add(target.text, 'read')
    else if (fd === '' || fd === '1') add(target.text, 'edit')
  }
  let start = 0
  while (start < args.length && (PREFIXES.has(args[start].toLowerCase()) || (dialect === 'bash' && /^[A-Za-z_]\w*=/.test(args[start])))) start += 1
  const name = args[start] === undefined ? '' : baseName(args[start])
  const rest = args.slice(start + 1)
  if (name === '') return { touches }
  if (dialect === 'bash') {
    bashCommand(name, rest, add)
    return { touches, ...(name === 'cd' || name === 'pushd' ? cdTo(rest, cwd, windows) : {}) }
  }
  powershellCommand(name, rest, add)
  return { touches, ...(PS_CD.has(name) ? cdTo(rest.filter((word) => !word.startsWith('-')), cwd, windows) : {}) }
}

function cdTo(rest: string[], cwd: string, windows: boolean): { cwd?: string } {
  const target = rest[0] === undefined ? null : resolvePath(rest[0], cwd, windows)
  return target ? { cwd: target } : {}
}

type Add = (word: string | undefined, kind: ShellTouch['kind']) => void

/** Reports the files of a Bash command through add(). */
function bashCommand(name: string, rest: string[], add: Add): void {
  if (BASH_READ.has(name)) {
    for (let index = 0; index < rest.length; index += 1) {
      const word = rest[index]
      if (BASH_VALUE_FLAGS.has(word)) index += 1
      else if (!word.startsWith('-') && !word.startsWith('+')) add(word, 'read')
    }
  } else if (name === 'sed') {
    const inPlace = rest.some((word) => /^-i/.test(word) || word === '--in-place' || /^-[a-z]*i/.test(word))
    const scripted = rest.some((word) => word === '-e' || word === '-f' || word === '--expression' || word === '--file')
    const files: string[] = []
    for (let index = 0; index < rest.length; index += 1) {
      const word = rest[index]
      if (word === '-e' || word === '-f' || word === '--expression' || word === '--file') index += 1
      else if (!word.startsWith('-')) files.push(word)
    }
    for (const file of scripted ? files : files.slice(1)) add(file, inPlace ? 'edit' : 'read')
  } else if (name === 'awk' || name === 'gawk') {
    const files: string[] = []
    const programFile = rest.includes('-f')
    for (let index = 0; index < rest.length; index += 1) {
      const word = rest[index]
      if (word === '-f' || word === '-v' || word === '-F') index += 1
      else if (!word.startsWith('-')) files.push(word)
    }
    // Without -f the first word is the program text itself.
    for (const file of programFile ? files : files.slice(1)) add(file, 'read')
  } else if (name === 'tee') {
    for (const word of rest) if (!word.startsWith('-')) add(word, 'edit')
  }
}

/** Reports the files of a PowerShell cmdlet through add(). */
function powershellCommand(name: string, rest: string[], add: Add): void {
  const kind: ShellTouch['kind'] | null = PS_READ.has(name) ? 'read' : PS_WRITE.has(name) ? 'edit' : PS_CREATE.has(name) ? 'create' : null
  if (kind === null) return
  if (kind === 'create') {
    const type = valueOf(rest, '-itemtype') ?? valueOf(rest, '-type')
    if (type !== undefined && type.toLowerCase() !== 'file') return
  }
  const paths: string[] = []
  let positional: string | undefined
  const words = joinLists(rest)
  for (let index = 0; index < words.length; index += 1) {
    const word = words[index]
    const lower = word.toLowerCase()
    if (PS_PATH_PARAMS.has(lower)) {
      if (words[index + 1] !== undefined) paths.push(words[index + 1])
      index += 1
    } else if (lower.startsWith('-') && lower.length > 1) {
      if (!PS_SWITCHES.has(lower)) index += 1
    } else if (positional === undefined) positional = word
  }
  // Only the first positional argument is the path: Set-Content file "text" has its value second.
  if (paths.length === 0 && positional !== undefined) paths.push(positional)
  for (const path of paths) for (const one of path.split(',')) add(one, kind)
}

/** PowerShell writes lists as `a, b`: the words around a comma belong together. */
function joinLists(rest: string[]): string[] {
  const out: string[] = []
  for (const word of rest) {
    const last = out[out.length - 1]
    if (last !== undefined && (last.endsWith(',') || word.startsWith(','))) out[out.length - 1] = last + word
    else out.push(word)
  }
  return out
}

function valueOf(rest: string[], param: string): string | undefined {
  const index = rest.findIndex((word) => word.toLowerCase() === param)
  return index < 0 ? undefined : rest[index + 1]
}

export interface ShellSegment {
  /** The folder this simple command ran in, after any cd before it on the line. */
  cwd: string
  /** Its words, operators left out. */
  words: string[]
}

/** Each simple command of a line with the folder it ran in, so a caller can spot `git commit` and where it ran. */
export function shellSegments(command: string, dialect: ShellDialect, cwd: string): ShellSegment[] {
  const windows = /^[A-Za-z]:/.test(cwd)
  let folder = slashes(cwd)
  const out: ShellSegment[] = []
  for (const words of commandsOf(tokenize(stripBodies(command, dialect), dialect))) {
    out.push({ cwd: folder, words: words.filter((token) => !token.op).map((token) => token.text) })
    const read = readCommand(words, dialect, folder, windows)
    if (read.cwd) folder = read.cwd
  }
  return out
}

/** The files a command line reads and writes, resolved against the folder it ran in. */
export function shellTouches(command: string, dialect: ShellDialect, cwd: string): ShellTouch[] {
  const windows = /^[A-Za-z]:/.test(cwd)
  let folder = slashes(cwd)
  const out: ShellTouch[] = []
  for (const words of commandsOf(tokenize(stripBodies(command, dialect), dialect))) {
    const read = readCommand(words, dialect, folder, windows)
    out.push(...read.touches)
    if (read.cwd) folder = read.cwd
  }
  const seen = new Set<string>()
  return out.filter((touch) => {
    const key = `${touch.kind}\u0000${touch.path}`
    if (seen.has(key)) return false
    seen.add(key)
    return true
  })
}

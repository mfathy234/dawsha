// Builds docs/native/feature-ledger.md from the real app surface: the renderer API (GridApi),
// CLI commands, MCP tools and remote routes. Run: node scripts/native-ledger.cjs
const ts = require('typescript')
const fs = require('node:fs')
const path = require('node:path')
const { execFileSync } = require('node:child_process')

const root = path.resolve(__dirname, '..')
const out = path.join(root, 'docs/native/feature-ledger.md')

// Milestone that owns each area (docs/plans/2026-12-15-native-rust-port.md).
const AREAS = [
  ['Terminal and sessions', 2, /pty|terminal|spawn|resize|write|kill|session|resume|recording|replay|scrollback|shell|turn|progress/i],
  ['Agents (Claude, Codex, Antigravity)', 2, /agent|claude|codex|agy|account|limit|usage|instruction|skill|todo|inventory|chat|relay/i],
  ['Companion, Mini window, tray', 2, /mini|tray|companion|pip|away|notif|badge/i],
  ['Settings, layouts, appearance', 2, /setting|layout|appearance|theme|accent|login|zoom|font|window|quit|desktop|update|version/i],
  ['Git, worktrees, checkpoints', 3, /git|worktree|branch|commit|checkpoint|diff|stash|merge|pr[A-Z]|prWatch|devops|pull/i],
  ['Missions', 3, /mission/i],
  ['Services, schedules, Docker, logs', 3, /service|schedule|docker|container|log|port|run|task|deps/i],
  ['Files and IDE', 4, /file|explorer|lsp|debug|profil|test|history|editor|search|symbol|nav|format|tools/i],
  ['HTTP, databases, connected tools', 5, /http|db|query|crypto|mcp|browser|diagram|preview|tunnel|clipboard|appTools/i],
  ['Remote access', 5, /remote|pair|tunnel/i]
]
// Calls whose names do not say their area.
const OVERRIDES = {
  'Terminal and sessions': ['onData', 'onExit', 'onFlushRequest', 'onStatus', 'listStatus', 'listResumable', 'listAllResumable', 'checkFolder', 'pickFolder', 'pickImage', 'openExternal', 'appInfo', 'cliReady', 'onCliNotice', 'onCloseCheck', 'linkedRepos', 'workRecap'],
  'Agents (Claude, Codex, Antigravity)': ['bridgeInstall', 'bridgeStatus', 'bridgeUninstall', 'revealHandoff', 'findSolution'],
  'Git, worktrees, checkpoints': ['compareCreate', 'compareRemove', 'compareStatus', 'revertChange', 'rewindInfo', 'stageChange', 'workbench.readHead'],
  'Files and IDE': ['callHierarchy', 'hover', 'quickOpen', 'staleCallers'],
  'Services, schedules, Docker, logs': ['listOps', 'onOps', 'trackOps', 'liveRequests', 'stopLiveRequests'],
  'Remote access': ['remoteAccess']
}
const areaOf = (name) => {
  const key = name.replace(' ', '.')
  const fixed = Object.entries(OVERRIDES).find(([, names]) => names.includes(key) || names.includes(name))
  if (fixed) return AREAS.find(([area]) => area === fixed[0])
  return AREAS.find(([, , re]) => re.test(name)) ?? ['General', 2]
}

function apiMembers() {
  const config = ts.getParsedCommandLineOfConfigFile(path.join(root, 'tsconfig.json'), {}, { ...ts.sys, onUnRecoverableConfigFileDiagnostic: () => {} })
  const program = ts.createProgram({ rootNames: [path.join(root, 'src/shared/api.ts')], options: { ...config.options, noEmit: true } })
  const checker = program.getTypeChecker()
  const file = program.getSourceFile(path.join(root, 'src/shared/api.ts'))
  let grid
  ts.forEachChild(file, (n) => { if (ts.isInterfaceDeclaration(n) && n.name.text === 'GridApi') grid = checker.getTypeAtLocation(n) })
  const rows = []
  for (const prop of checker.getPropertiesOfType(grid)) {
    const type = checker.getTypeOfSymbol(prop)
    if (type.getCallSignatures().length > 0) { rows.push({ group: null, name: prop.name }); continue }
    const inner = checker.getPropertiesOfType(type).filter((p) => checker.getTypeOfSymbol(p).getCallSignatures().length > 0)
    if (inner.length === 0) { rows.push({ group: null, name: prop.name }); continue }
    for (const m of inner) rows.push({ group: prop.name, name: m.name })
  }
  return rows
}

function testsMentioning(names) {
  const hits = new Map(names.map((n) => [n, []]))
  const files = execFileSync('git', ['ls-files', 'tests/e2e', 'tests/unit'], { cwd: root, encoding: 'utf8' }).split('\n').filter(Boolean)
  for (const f of files) {
    const text = fs.readFileSync(path.join(root, f), 'utf8')
    for (const n of names) if (hits.get(n).length < 2 && new RegExp(`\\b${n}\\b`).test(text)) hits.get(n).push(path.basename(f))
  }
  return hits
}

function grab(file, re) {
  const text = fs.readFileSync(path.join(root, file), 'utf8')
  return [...new Set([...text.matchAll(re)].map((m) => m[1]))].sort()
}

const api = apiMembers()
const tests = testsMentioning([...new Set(api.map((r) => r.name))])
const byArea = new Map()
for (const r of api) {
  const [area, milestone] = areaOf(r.group ? `${r.group} ${r.name}` : r.name)
  if (!byArea.has(area)) byArea.set(area, { milestone, rows: [] })
  byArea.get(area).rows.push(r)
}
const cli = grab('src/shared/cli.ts', /\{ kind: '([a-z-]+)'/g)
const mcp = grab('build/dawsha-cli.cjs', /\b((?:http|missions)_[a-z_]+)/g)
const remote = execFileSync('git', ['grep', '-ohE', "['\"`]/api/[a-zA-Z0-9/_-]+", '--', 'src/main/remote*.ts'], { cwd: root, encoding: 'utf8' })
  .split('\n').filter(Boolean).map((s) => s.slice(1).replace(/\/$/, '')).filter((v, i, a) => a.indexOf(v) === i).sort()

const head = '| Feature | Owner milestone | Fixture | Status | Acceptance test |\n|---|---|---|---|---|'
const lines = [
  '# Native feature ledger',
  '',
  'Generated by `node scripts/native-ledger.cjs` from the v1.16.5 code: the renderer API (`src/shared/api.ts`), CLI commands, MCP tools and remote routes. Regenerate after each release; hand-edit only the Fixture, Status and Acceptance test columns in a copy kept beside it once porting starts.',
  '',
  `Totals: ${api.length} API calls, ${cli.length} CLI commands, ${mcp.length} MCP tools, ${remote.length} remote routes.`,
  '',
  'Status: `todo` (not ported), `wip`, `parity` (acceptance test passes on native). "Acceptance test" lists existing Electron tests that exercise the call; the native port must pass an equivalent.',
  ''
]
const sorted = [...byArea.entries()].sort((a, b) => a[1].milestone - b[1].milestone || a[0].localeCompare(b[0]))
for (const [area, { milestone, rows }] of sorted) {
  lines.push(`## ${area} (milestone ${milestone}, ${rows.length})`, '', head)
  for (const r of rows.sort((a, b) => `${a.group ?? ''}.${a.name}`.localeCompare(`${b.group ?? ''}.${b.name}`))) {
    const t = tests.get(r.name)
    lines.push(`| \`${r.group ? `${r.group}.` : ''}${r.name}\` | ${milestone} | - | todo | ${t.length ? t.join(', ') : '**none**'} |`)
  }
  lines.push('')
}
lines.push('## CLI (milestone 5)', '', head, ...cli.map((c) => `| \`dawsha ${c}\` | 5 | - | todo | cli tests |`), '')
lines.push('## MCP tools (milestone 3 for missions, 5 for HTTP)', '', head, ...mcp.map((m) => `| \`${m}\` | ${m.startsWith('missions') ? 3 : 5} | - | todo | ${m.startsWith('missions') ? 'missionsMcp.test.ts' : 'httpAgentMcp.test.ts'} |`), '')
lines.push('## Remote routes (milestone 5)', '', head, ...remote.map((r) => `| \`${r}\` | 5 | - | todo | remote tests |`), '')
fs.mkdirSync(path.dirname(out), { recursive: true })
fs.writeFileSync(out, lines.join('\n'))
console.log(`wrote ${path.relative(root, out)}: ${api.length} api, ${cli.length} cli, ${mcp.length} mcp, ${remote.length} remote`)

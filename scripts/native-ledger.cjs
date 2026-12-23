// Builds docs/native/feature-ledger.md from the real app surface: the renderer API (GridApi),
// CLI commands, MCP tools and remote routes, with statuses from docs/native/ledger-status.json.
// Run: node scripts/native-ledger.cjs
const ts = require('typescript')
const fs = require('node:fs')
const path = require('node:path')
const { execFileSync } = require('node:child_process')

const root = path.resolve(__dirname, '..')
const out = path.join(root, 'docs/native/feature-ledger.md')
const statusFile = path.join(root, 'docs/native/ledger-status.json')
const STATUSES = ['done', 'partly', 'missing', 'not needed', 'todo']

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

function grab(file, re) {
  const text = fs.readFileSync(path.join(root, file), 'utf8')
  return [...new Set([...text.matchAll(re)].map((m) => m[1]))].sort()
}

const api = apiMembers()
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

const statuses = fs.existsSync(statusFile) ? JSON.parse(fs.readFileSync(statusFile, 'utf8')) : {}
const cell = (text) => String(text || '-').replace(/\|/g, '\\|').replace(/\s+/g, ' ')
const statusOf = (name) => {
  const status = statuses[name]?.status ?? 'todo'
  if (!STATUSES.includes(status)) throw new Error(`unknown status "${status}" for ${name}`)
  return status
}

const sections = [...byArea.entries()]
  .sort((a, b) => a[1].milestone - b[1].milestone || a[0].localeCompare(b[0]))
  .map(([area, { milestone, rows }]) => ({
    area,
    title: `${area} (milestone ${milestone}, ${rows.length})`,
    names: rows.map((r) => (r.group ? `${r.group}.${r.name}` : r.name)).sort((a, b) => a.localeCompare(b))
  }))
sections.push(
  { area: 'CLI', title: 'CLI (milestone 5)', names: cli.map((c) => `dawsha ${c}`) },
  { area: 'MCP tools', title: 'MCP tools (milestone 3 for missions, 5 for HTTP)', names: mcp },
  { area: 'Remote routes', title: 'Remote routes (milestone 5)', names: remote }
)

const everyName = sections.flatMap((section) => section.names)
const unknown = Object.keys(statuses).filter((name) => !everyName.includes(name))
if (unknown.length) console.warn(`entries without a row: ${unknown.join(', ')}`)

const totalRow = (label, names) =>
  `| ${label} | ${STATUSES.map((status) => names.filter((name) => statusOf(name) === status).length).join(' | ')} | ${names.length} |`

const lines = [
  '# Native feature ledger',
  '',
  'Generated by `node scripts/native-ledger.cjs` from the v1.16.6 code: the renderer API (`src/shared/api.ts`), CLI commands, MCP tools and remote routes. Do not edit this file; change `ledger-status.json` and run the script again.',
  '',
  `Totals: ${api.length} API calls, ${cli.length} CLI commands, ${mcp.length} MCP tools, ${remote.length} remote routes.`,
  '',
  'Status: `done` (a person can reach it and it does all of it), `partly` (the note says what is missing), `missing` (no way to do it), `not needed` (plumbing of the Electron app only), `todo` (not checked). The statuses come from reading the code, not from running the app.',
  '',
  '| Area | Done | Partly | Missing | Not needed | Todo | Rows |',
  '|---|---|---|---|---|---|---|',
  ...sections.map((section) => totalRow(section.area, section.names)),
  totalRow('**All**', everyName),
  ''
]
for (const section of sections) {
  lines.push(`## ${section.title}`, '', '| Feature | Status | Native code | Note |', '|---|---|---|---|')
  for (const name of section.names) {
    const entry = statuses[name]
    lines.push(`| \`${name}\` | ${statusOf(name)} | ${cell(entry?.native)} | ${cell(entry?.note)} |`)
  }
  lines.push('')
}
fs.mkdirSync(path.dirname(out), { recursive: true })
fs.writeFileSync(out, lines.join('\n'))
console.log(`wrote ${path.relative(root, out)}: ${api.length} api, ${cli.length} cli, ${mcp.length} mcp, ${remote.length} remote`)

import { dropdown } from './dropdown'
import type { Collection, RunProgress, RunRecord } from '../../shared/http/types'
import { h, icon } from '../dom'
import { toast } from '../components/toast'
import { clockTime, dayLabel, formatMs, methodClass } from './format'
import { http } from './httpClient'
import { HX } from './httpIcons'
import { httpUi } from './httpState'
import { openMenu, type MenuEntry } from './menus'
import { region } from './region'
import { mergeProgress, progressTotals } from './runProgress'
import { reorder, requestsUnder } from './treeModel'
import { empty, hxCheck } from './ui'
import { newCollection } from './httpWorkspace'

interface RunUi {
  collectionId: string | null
  folderId: string | null
  order: string[]
  unticked: Set<string>
  iterations: number
  delayMs: number
  dataFile: string | null
  stopOnFailure: boolean
  keepVariables: boolean
  saveResponses: boolean
  runId: string | null
  progress: RunProgress | null
  viewing: RunRecord | null
  scopeKey: string
}

const ui: RunUi = { collectionId: null, folderId: null, order: [], unticked: new Set(), iterations: 1, delayMs: 0, dataFile: null, stopOnFailure: false, keepVariables: false, saveResponses: true, runId: null, progress: null, viewing: null, scopeKey: '' }
let subscribed = false
let dragFrom = -1
let redrawResults: () => void = () => undefined

function collectionOf(): Collection | null {
  const collections = httpUi.state.workspace?.collections ?? []
  return collections.find((entry) => entry.id === ui.collectionId) ?? collections[0] ?? null
}

function syncScope(): Collection | null {
  const collection = collectionOf()
  if (!collection) return null
  ui.collectionId = collection.id
  const key = `${collection.id}:${ui.folderId}`
  if (key !== ui.scopeKey) {
    ui.scopeKey = key
    ui.order = requestsUnder(collection, ui.folderId)
    ui.unticked = new Set()
    ui.progress = null
    ui.viewing = null
  }
  return collection
}

function scopeEntries(): MenuEntry[] {
  return (httpUi.state.workspace?.collections ?? []).flatMap((collection): MenuEntry[] => [
    { label: collection.name, tick: ui.collectionId === collection.id && ui.folderId === null, onSelect: () => { ui.collectionId = collection.id; ui.folderId = null; httpUi.set({}, 'page') } },
    ...Object.values(collection.folders).map((folder): MenuEntry => ({ label: `${collection.name} / ${folder.name}`, tick: ui.folderId === folder.id, onSelect: () => { ui.collectionId = collection.id; ui.folderId = folder.id; httpUi.set({}, 'page') } }))
  ])
}

async function start(collection: Collection): Promise<void> {
  const requestIds = ui.order.filter((id) => !ui.unticked.has(id))
  if (requestIds.length === 0) return void toast('Tick at least one request to run.', 'info')
  ui.viewing = null
  ui.progress = { runId: '', done: false, total: requestIds.length * ui.iterations, steps: [] }
  redrawResults()
  ui.runId = await http().startRun({ projectDir: httpUi.state.projectDir, collectionId: collection.id, folderId: ui.folderId, requestIds, environmentId: httpUi.state.workspace?.activeEnvironmentId ?? null, iterations: ui.iterations, delayMs: ui.delayMs, dataFile: ui.dataFile, stopOnFailure: ui.stopOnFailure, keepVariables: ui.keepVariables, saveResponses: ui.saveResponses })
}

const runTotals = (record: RunRecord): { passed: number; failed: number } => progressTotals(record.progress)

async function openPastRuns(anchor: Element): Promise<void> {
  const runs = await http().listRuns(httpUi.state.projectDir).catch((): RunRecord[] => [])
  if (runs.length === 0) return void toast('No past runs yet. Finished runs are kept here.', 'info')
  openMenu(anchor, runs.map((record): MenuEntry => {
    const totals = runTotals(record)
    return { label: `${dayLabel(record.at)} ${clockTime(record.at)} · ${record.collectionName}${record.folderName ? ` / ${record.folderName}` : ''}`, hint: `${totals.passed} passed, ${totals.failed} failed`, tick: ui.viewing?.runId === record.runId, onSelect: () => void http().getRun(httpUi.state.projectDir, record.runId).then((full) => { if (!full) return toast('That run is no longer kept.', 'error'); ui.viewing = full; ui.progress = full.progress; httpUi.set({}, 'page') }) }
  }), 380)
}

async function exportResults(): Promise<void> {
  if (!ui.progress) return
  try {
    const saved = await http().saveFile({ purpose: 'run-results', suggestedName: 'run-results.json', source: { text: JSON.stringify(ui.progress, null, 2) } })
    if (saved) toast(`Saved ${saved}.`, 'info')
  } catch {
    toast('The results could not be saved.', 'error')
  }
}

const numberInput = (value: number, label: string, onChange: (value: number) => void): HTMLInputElement => {
  const input = h('input', { class: 'hx-cell hx-mono', type: 'number', min: '0', value: String(value), 'aria-label': label })
  input.addEventListener('change', () => {
    const parsed = Math.max(label === 'Iterations' ? 1 : 0, Math.round(Number(input.value)))
    input.value = String(Number.isFinite(parsed) ? parsed : value)
    onChange(Number(input.value))
  })
  return input
}

function orderList(collection: Collection): HTMLElement {
  const list = h('div', { class: 'hx-order', role: 'list', 'aria-label': 'Run order' })
  ui.order.forEach((id, index) => {
    const request = collection.requests[id]
    if (!request) return
    const row = h('div', { class: 'hx-node', role: 'listitem', draggable: 'true', 'data-run-row': id }, hxCheck(!ui.unticked.has(id), `Run ${request.name}`, (value) => { ui.unticked = new Set(value ? [...ui.unticked].filter((entry) => entry !== id) : [...ui.unticked, id]); httpUi.set({}, 'page') }), h('span', { class: `hx-mt ${methodClass(request.method)}` }, request.method), h('span', { class: 'hx-nm', dir: 'auto', title: request.name }, request.name), h('span', { class: 'hx-meta' }, icon(HX.grip)))
    row.addEventListener('dragstart', () => { dragFrom = index })
    row.addEventListener('dragover', (event) => { event.preventDefault(); row.classList.toggle('drop-before', event.clientY < row.getBoundingClientRect().top + row.offsetHeight / 2); row.classList.toggle('drop-after', !row.classList.contains('drop-before')) })
    row.addEventListener('dragleave', () => row.classList.remove('drop-before', 'drop-after'))
    row.addEventListener('drop', (event) => {
      event.preventDefault()
      const after = row.classList.contains('drop-after')
      const slot = after ? index + 1 : index
      ui.order = reorder(ui.order, dragFrom, dragFrom < slot ? slot - 1 : slot)
      dragFrom = -1
      httpUi.set({}, 'page')
    })
    list.append(row)
  })
  return list
}

function runSettings(collection: Collection, scopeLabel: string): HTMLElement {
  const { workspace } = httpUi.state
  const env = dropdown('Environment', 'hx-run-env', [{ id: '', label: 'No environment' }, ...(workspace?.environments ?? []).map((entry) => ({ id: entry.id, label: entry.name }))], workspace?.activeEnvironmentId ?? '', (value) => void http().setActiveEnvironment(httpUi.state.projectDir, value || null).then(() => httpUi.set((state) => ({ workspace: state.workspace && { ...state.workspace, activeEnvironmentId: value || null } }), 'chrome', 'page')), 240)
  const fileName = ui.dataFile?.split(/[\\/]/).pop() || 'Choose file…'
  const data = h('button', { class: 'btn small', type: 'button', title: ui.dataFile ?? undefined, onClick: () => void http().pickFile('data').then((file) => { if (file) { ui.dataFile = file; httpUi.set({}, 'page') } }) }, h('span', { class: 'hx-nm' }, fileName))
  const row = (label: string, control: Node): HTMLElement => h('div', { class: 'hx-form-row' }, h('span', {}, label), control)
  const running = ui.progress !== null && !ui.progress.done
  const count = ui.order.length - ui.unticked.size
  return h(
    'section',
    { class: 'hx-run-settings' },
    h('h3', {}, 'Run settings'),
    row('Environment', env),
    row('Iterations', h('span', { class: 'hx-field' }, numberInput(ui.iterations, 'Iterations', (value) => { ui.iterations = value }))),
    row('Delay (ms)', h('span', { class: 'hx-field' }, numberInput(ui.delayMs, 'Delay', (value) => { ui.delayMs = value }))),
    row('Data file', h('span', { class: 'hx-run-file' }, data, ui.dataFile ? h('button', { class: 'btn ghost small', type: 'button', 'aria-label': 'Remove the data file', onClick: () => { ui.dataFile = null; httpUi.set({}, 'page') } }, icon(HX.x)) : null)),
    row('On failure', dropdown<'continue' | 'stop'>('On failure', 'hx-on-failure', [{ id: 'continue', label: 'Keep going' }, { id: 'stop', label: 'Stop the run' }], ui.stopOnFailure ? 'stop' : 'continue', (value) => { ui.stopOnFailure = value === 'stop'; httpUi.set({}, 'page') }, 200)),
    h('div', { class: 'hx-run-options' },
      h('label', {}, hxCheck(ui.saveResponses, 'Save responses', (value) => { ui.saveResponses = value; httpUi.set({}, 'page') }), 'Save responses'),
      h('label', {}, hxCheck(ui.keepVariables, 'Keep variable values', (value) => { ui.keepVariables = value; httpUi.set({}, 'page') }), 'Keep variable values')),
    running
      ? h('button', { class: 'btn ghost hx-run-action', type: 'button', onClick: () => void (ui.runId ? http().stopRun(ui.runId) : Promise.resolve()) }, 'Stop the run')
      : h('button', { class: 'hx-primary hx-run-action', type: 'button', id: 'hx-run', title: scopeLabel, onClick: () => void start(collection) }, `Run ${count} ${count === 1 ? 'request' : 'requests'}`)
  )
}

function runResults(): HTMLElement {
  const card = h('section', { class: 'hx-run-results', 'aria-label': 'Run results' })
  redrawResults = (): void => {
    const progress = ui.progress
    card.toggleAttribute('data-has-run', progress !== null)
    if (!progress) return card.replaceChildren(h('p', { class: 'hx-muted hx-run-empty' }, 'Results appear here after a run.'))
    const steps = progress.steps
    const viewing = ui.viewing
    const { completed, passed, failed } = progressTotals(progress)
    const times = steps.flatMap((step) => (step.totalMs === null ? [] : [step.totalMs]))
    const stat = (value: string, label: string, color = ''): HTMLElement => h('div', {}, h('b', { style: color ? `color:${color}` : '' }, value), h('span', {}, label))
    const iterations = [...new Set(steps.map((step) => step.iteration))]
    card.replaceChildren(
      ...(viewing ? [h('div', { class: 'hx-runviewing', 'data-past-run': viewing.runId }, `Past run from ${dayLabel(viewing.at)} ${clockTime(viewing.at)}: ${viewing.collectionName}${viewing.folderName ? ` / ${viewing.folderName}` : ''}${viewing.environmentName ? `, ${viewing.environmentName}` : ''}, ${viewing.iterations} ${viewing.iterations === 1 ? 'iteration' : 'iterations'}`, h('span', { class: 'hx-grow' }), h('button', { class: 'btn ghost small', type: 'button', onClick: () => { ui.viewing = null; ui.progress = null; httpUi.set({}, 'page') } }, 'Close'))] : []),
      h('div', { class: 'hx-summary' }, stat(String(completed), 'requests'), stat(String(passed), 'tests passed', 'var(--hx-green)'), stat(String(failed), 'failed', failed > 0 ? 'var(--danger)' : ''), stat(formatMs(times.reduce((a, b) => a + b, 0)), 'total'), stat(formatMs(times.length ? times.reduce((a, b) => a + b, 0) / times.length : null), 'average'), h('span', { class: 'hx-grow' }), h('button', { class: 'btn', type: 'button', id: 'hx-export-results', onClick: () => void exportResults() }, 'Export results'), progress.done && !viewing ? h('button', { class: 'btn', type: 'button', id: 'hx-run-again', onClick: () => { const collection = collectionOf(); if (collection) void start(collection) } }, 'Run again') : null),
      h('div', { class: 'hx-progress', role: 'progressbar', 'aria-valuenow': String(completed), 'aria-valuemax': String(progress.total) }, h('i', { style: `width:${progress.total ? (completed / progress.total) * 100 : 0}%` })),
      ...(completed > steps.length ? [h('div', { class: 'hx-muted', style: 'padding:4px 12px;font-size:12px' }, `Showing the first ${steps.length} of ${completed} requests. The totals above count them all.`)] : []),
      h('div', { style: 'overflow:auto;flex:1;user-select:text' }, ...iterations.flatMap((iteration) => [h('div', { class: 'hx-iter' }, `Iteration ${iteration}`), ...steps.filter((step) => step.iteration === iteration).map((step) => {
        const ok = step.tests.filter((test) => test.passed).length
        return h('div', { class: 'hx-runrow', 'data-step': step.requestId }, h('span', { class: `hx-mono ${methodClass(step.method)}` }, step.method), h('span', { class: 'hx-nm', dir: 'auto', title: step.name }, step.name), h('span', { class: 'hx-mono', style: `color:${step.status !== null && step.status < 300 ? 'var(--hx-green)' : 'var(--danger)'}` }, step.status === null ? 'err' : String(step.status)), h('span', { class: 'hx-mono hx-muted' }, formatMs(step.totalMs)), h('span', { style: `color:${ok === step.tests.length ? 'var(--hx-green)' : 'var(--danger)'}` }, step.error ?? `${ok}/${step.tests.length} tests`))
      })]))
    )
  }
  redrawResults()
  return card
}

export function runnerPage(): HTMLElement {
  if (!subscribed) {
    subscribed = true
    http().onRunProgress((progress) => {
      if (ui.runId !== null && progress.runId !== ui.runId && ui.progress?.runId !== '') return
      ui.progress = mergeProgress(ui.progress, progress)
      redrawResults()
      if (progress.done) httpUi.set({}, 'page')
    })
  }
  return region('div', 'hx-page', ['page'], (el) => {
    const collection = syncScope()
    if (!collection) return el.replaceChildren(empty('Nothing to run', 'Make a collection and save requests into it, then run them in order here.', h('button', { class: 'btn', type: 'button', onClick: () => void newCollection() }, icon(HX.plus), 'New collection')))
    const folder = ui.folderId ? collection.folders[ui.folderId] : undefined
    const scopeLabel = folder ? `${collection.name} / ${folder.name}` : collection.name
    const scope = h('button', { class: 'btn ghost hx-run-scope', type: 'button', id: 'hx-scope', title: scopeLabel, 'aria-haspopup': 'menu', onClick: () => openMenu(scope, scopeEntries(), 260) }, h('span', { class: 'hx-nm' }, scopeLabel), icon(HX.chev))
    const env = httpUi.state.workspace?.environments.find((entry) => entry.id === httpUi.state.workspace?.activeEnvironmentId)?.name
    const command = `dawsha http runner "${collection.name}${folder ? `/${folder.name}` : ''}"${env ? ` --env ${env}` : ''}`
    el.replaceChildren(
      h('div', { class: 'hx-page-head' }, h('h2', {}, 'Runner'), scope, h('button', { class: 'btn ghost', type: 'button', id: 'hx-past-runs', 'aria-haspopup': 'menu', onClick: (event: Event) => void openPastRuns(event.currentTarget as Element) }, 'Past runs', icon(HX.chev)), h('button', { class: 'btn ghost small hx-run-command', type: 'button', title: `Copy command: ${command}`, 'aria-label': 'Copy runner command', onClick: () => { void navigator.clipboard.writeText(command).then(() => toast('Command copied.', 'info')) } }, command, icon(HX.copy))),
      h('div', { class: 'hx-runner' }, h('section', { class: 'hx-run-order' }, h('h3', {}, 'Run order'), orderList(collection)), runSettings(collection, scopeLabel), runResults())
    )
  })
}

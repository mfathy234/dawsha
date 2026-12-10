import type { Collection, RunProgress, RunRecord } from '../../shared/http/types'
import { h, icon } from '../dom'
import { toast } from '../components/toast'
import { clockTime, dayLabel, formatMs, methodClass } from './format'
import { http } from './httpClient'
import { HX } from './httpIcons'
import { httpUi } from './httpState'
import { openMenu, type MenuEntry } from './menus'
import { region } from './region'
import { reorder, requestsUnder } from './treeModel'
import { hxCheck } from './ui'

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

const runTotals = (record: RunRecord): { passed: number; failed: number } => {
  const tests = record.progress.steps.flatMap((step) => step.tests)
  const failedSteps = record.progress.steps.filter((step) => step.error).length
  return { passed: tests.filter((test) => test.passed).length, failed: tests.filter((test) => !test.passed).length + failedSteps }
}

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
    const row = h('div', { class: 'hx-node', role: 'listitem', draggable: 'true', 'data-run-row': id }, hxCheck(!ui.unticked.has(id), `Run ${request.name}`, (value) => { ui.unticked = new Set(value ? [...ui.unticked].filter((entry) => entry !== id) : [...ui.unticked, id]); httpUi.set({}, 'page') }), h('span', { class: `hx-mt ${methodClass(request.method)}` }, request.method), h('span', { class: 'hx-nm', dir: 'auto' }, request.name), h('span', { class: 'hx-meta' }, icon(HX.grip)))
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

function configCard(collection: Collection): HTMLElement {
  const { workspace } = httpUi.state
  const env = h('select', { class: 'hx-select', 'aria-label': 'Environment', onChange: (event: Event) => void http().setActiveEnvironment(httpUi.state.projectDir, (event.target as HTMLSelectElement).value || null).then(() => httpUi.set((state) => ({ workspace: state.workspace && { ...state.workspace, activeEnvironmentId: (event.target as HTMLSelectElement).value || null } }), 'chrome')) }, h('option', { value: '' }, 'No environment'), ...(workspace?.environments ?? []).map((entry) => h('option', { value: entry.id, selected: entry.id === workspace?.activeEnvironmentId }, entry.name)))
  const data = h('button', { class: 'hx-btn small', type: 'button', onClick: () => void http().pickFile('data').then((file) => { if (file) { ui.dataFile = file; httpUi.set({}, 'page') } }) }, ui.dataFile ? (ui.dataFile.split(/[\\/]/).pop() ?? ui.dataFile) : 'Choose file…')
  const row = (label: string, control: Node): HTMLElement => h('div', { class: 'hx-form-row' }, h('span', {}, label), control)
  const running = ui.progress !== null && !ui.progress.done
  return h(
    'div',
    { class: 'hx-card' },
    h('div', { style: 'padding:12px 12px 4px;font-weight:500' }, 'Run order'),
    orderList(collection),
    h('div', { style: 'border-top:1px solid var(--line);padding:6px 0' },
      row('Environment', env),
      row('Iterations', h('span', { class: 'hx-field' }, numberInput(ui.iterations, 'Iterations', (value) => { ui.iterations = value }))),
      row('Delay (ms)', h('span', { class: 'hx-field' }, numberInput(ui.delayMs, 'Delay', (value) => { ui.delayMs = value }))),
      row('Data file', h('span', { style: 'display:flex;gap:4px;align-items:center' }, data, ui.dataFile ? h('button', { class: 'hx-ghost small', type: 'button', 'aria-label': 'Remove the data file', onClick: () => { ui.dataFile = null; httpUi.set({}, 'page') } }, icon(HX.x)) : null)),
      row('On failure', h('select', { class: 'hx-select', id: 'hx-on-failure', 'aria-label': 'On failure', onChange: (event: Event) => { ui.stopOnFailure = (event.target as HTMLSelectElement).value === 'stop' } }, h('option', { value: 'continue', selected: !ui.stopOnFailure }, 'Keep going'), h('option', { value: 'stop', selected: ui.stopOnFailure }, 'Stop the run'))),
      h('div', { style: 'display:flex;gap:14px;padding:6px 12px 2px;color:var(--text-2);flex-wrap:wrap' },
        h('label', { style: 'display:flex;gap:6px;align-items:center' }, hxCheck(ui.saveResponses, 'Save responses', (value) => { ui.saveResponses = value; httpUi.set({}, 'page') }), 'Save responses'),
        h('label', { style: 'display:flex;gap:6px;align-items:center' }, hxCheck(ui.keepVariables, 'Keep variable values', (value) => { ui.keepVariables = value; httpUi.set({}, 'page') }), 'Keep variable values')),
      h('div', { style: 'padding:10px 12px' }, running ? h('button', { class: 'hx-btn', type: 'button', style: 'width:100%', onClick: () => void (ui.runId ? http().stopRun(ui.runId) : Promise.resolve()) }, 'Stop the run') : h('button', { class: 'hx-primary', type: 'button', id: 'hx-run', style: 'width:100%;justify-content:center', onClick: () => void start(collection) }, `Run ${ui.folderId ? (collection.folders[ui.folderId]?.name ?? collection.name) : collection.name}`)))
  )
}

function resultsCard(): HTMLElement {
  const card = h('div', { class: 'hx-card', role: 'region', 'aria-label': 'Run results' })
  redrawResults = (): void => {
    const progress = ui.progress
    if (!progress) return card.replaceChildren(h('div', { class: 'hx-empty' }, h('div', {}, h('h3', {}, 'No run yet'), h('p', {}, 'Pick what to run on the left and press Run.'))))
    const steps = progress.steps
    const viewing = ui.viewing
    const passed = steps.reduce((sum, step) => sum + step.tests.filter((test) => test.passed).length, 0)
    const failed = steps.reduce((sum, step) => sum + step.tests.filter((test) => !test.passed).length, 0) + steps.filter((step) => step.error || (step.status !== null && step.status >= 400 && step.tests.length === 0)).length
    const times = steps.flatMap((step) => (step.totalMs === null ? [] : [step.totalMs]))
    const stat = (value: string, label: string, color = ''): HTMLElement => h('div', {}, h('b', { style: color ? `color:${color}` : '' }, value), h('span', {}, label))
    const iterations = [...new Set(steps.map((step) => step.iteration))]
    card.replaceChildren(
      ...(viewing ? [h('div', { class: 'hx-runviewing', 'data-past-run': viewing.runId }, `Past run from ${dayLabel(viewing.at)} ${clockTime(viewing.at)}: ${viewing.collectionName}${viewing.folderName ? ` / ${viewing.folderName}` : ''}${viewing.environmentName ? `, ${viewing.environmentName}` : ''}, ${viewing.iterations} ${viewing.iterations === 1 ? 'iteration' : 'iterations'}`, h('span', { class: 'hx-grow' }), h('button', { class: 'hx-ghost small', type: 'button', onClick: () => { ui.viewing = null; ui.progress = null; httpUi.set({}, 'page') } }, 'Close'))] : []),
      h('div', { class: 'hx-summary' }, stat(String(steps.length), 'requests'), stat(String(passed), 'tests passed', 'var(--hx-green)'), stat(String(failed), 'failed', failed > 0 ? 'var(--danger)' : ''), stat(formatMs(times.reduce((a, b) => a + b, 0)), 'total'), stat(formatMs(times.length ? times.reduce((a, b) => a + b, 0) / times.length : null), 'average'), h('span', { class: 'hx-grow' }), h('button', { class: 'hx-btn', type: 'button', id: 'hx-export-results', onClick: () => void exportResults() }, 'Export results'), progress.done && !viewing ? h('button', { class: 'hx-btn', type: 'button', id: 'hx-run-again', onClick: () => { const collection = collectionOf(); if (collection) void start(collection) } }, 'Run again') : null),
      h('div', { class: 'hx-progress', role: 'progressbar', 'aria-valuenow': String(steps.length), 'aria-valuemax': String(progress.total) }, h('i', { style: `width:${progress.total ? (steps.length / progress.total) * 100 : 0}%` })),
      h('div', { style: 'overflow:auto;flex:1;user-select:text' }, ...iterations.flatMap((iteration) => [h('div', { class: 'hx-iter' }, `Iteration ${iteration}`), ...steps.filter((step) => step.iteration === iteration).map((step) => {
        const ok = step.tests.filter((test) => test.passed).length
        return h('div', { class: 'hx-runrow', 'data-step': step.requestId }, h('span', { class: `hx-mono ${methodClass(step.method)}` }, step.method), h('span', { dir: 'auto' }, step.name), h('span', { class: 'hx-mono', style: `color:${step.status !== null && step.status < 300 ? 'var(--hx-green)' : 'var(--danger)'}` }, step.status === null ? 'err' : String(step.status)), h('span', { class: 'hx-mono hx-muted' }, formatMs(step.totalMs)), h('span', { style: `color:${ok === step.tests.length ? 'var(--hx-green)' : 'var(--danger)'}` }, step.error ?? `${ok}/${step.tests.length} tests`))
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
      ui.progress = progress
      redrawResults()
      if (progress.done) httpUi.set({}, 'page')
    })
  }
  return region('div', 'hx-page', ['page'], (el) => {
    const collection = syncScope()
    if (!collection) return el.replaceChildren(h('div', { class: 'hx-empty' }, h('div', {}, h('h3', {}, 'Nothing to run'), h('p', {}, 'Create or import a collection first.'))))
    const scope = h('button', { class: 'hx-ghost', type: 'button', id: 'hx-scope', 'aria-haspopup': 'menu', onClick: () => openMenu(scope, scopeEntries(), 260) }, ui.folderId ? `${collection.name} / ${collection.folders[ui.folderId]?.name ?? ''}` : collection.name, icon(HX.chev))
    const env = httpUi.state.workspace?.environments.find((entry) => entry.id === httpUi.state.workspace?.activeEnvironmentId)?.name
    el.replaceChildren(
      h('div', { class: 'hx-page-head' }, h('h2', {}, 'Runner'), scope, h('button', { class: 'hx-ghost', type: 'button', id: 'hx-past-runs', 'aria-haspopup': 'menu', onClick: (event: Event) => void openPastRuns(event.currentTarget as Element) }, 'Past runs', icon(HX.chev)), h('span', { class: 'hx-grow' }), h('span', { class: 'hx-muted hx-mono', style: 'font-size:12px' }, `dawsha http runner "${collection.name}${ui.folderId ? `/${collection.folders[ui.folderId]?.name}` : ''}"${env ? ` --env ${env}` : ''}`)),
      h('div', { class: 'hx-runner' }, configCard(collection), resultsCard())
    )
  })
}

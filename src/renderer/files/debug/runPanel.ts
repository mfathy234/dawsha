import type { BuildProblem } from '../../../shared/debug'
import { api } from '../../api'
import { h } from '../../dom'
import type { PanelExtra } from '../bottomPanel'
import type { PanelHost } from '../panelRegistry'
import { OutputView } from './outputView'
import { CONSOLE_ID, slotApps, slotId } from './slots'
import { debugStore } from './store'

type Subscribe = (cb: () => void) => void

function problemRow(problem: BuildProblem, host: PanelHost): HTMLElement {
  const place = `${problem.file}:${problem.line}`
  return h('button', { class: `dbg-problem ${problem.severity}`, type: 'button', title: place, onClick: () => host.open(problem.file, problem.line) },
    h('b', {}, problem.severity === 'error' ? 'Error' : 'Warning'), h('span', { class: 'dbg-problem-msg' }, `${problem.code ? `${problem.code} ` : ''}${problem.message}`), h('span', { class: 'dbg-problem-at' }, place))
}

/** One of the eight "Run: app" tabs. It shows whichever app holds its place in the list and hides while there is none. */
export function createRunSlot(index: number, host: PanelHost): PanelExtra & { subscribe: Subscribe } {
  const output = new OutputView()
  const list = h('div', { class: 'dbg-problems', hidden: true })
  const el = h('div', { class: 'dbg-run-panel', id: `files-${slotId(index)}`, role: 'tabpanel', hidden: true }, list, output.el)
  let appId: string | null = null
  let lastSeq = 0
  let active = false
  let notify: () => void = () => undefined

  const current = () => slotApps()[index] ?? null

  const load = async (id: string): Promise<void> => {
    output.clear()
    lastSeq = 0
    if (typeof api.debug?.output !== 'function') return
    const backlog = await api.debug.output(id).catch(() => null)
    if (backlog && appId === id) {
      output.append(backlog.text)
      lastSeq = Math.max(lastSeq, backlog.seq)
    }
  }

  const showProblems = (): void => {
    const problems = appId ? debugStore.problems.get(appId) ?? [] : []
    list.hidden = problems.length === 0
    list.replaceChildren(...problems.slice(0, 100).map((problem) => problemRow(problem, host)))
  }

  const sync = (): void => {
    const app = current()
    const next = app?.id ?? null
    if (next !== appId) {
      appId = next
      output.clear()
      lastSeq = 0
      if (next && active) void load(next)
    }
    showProblems()
    notify()
  }

  debugStore.subscribe(sync)
  debugStore.onOutput((chunk) => {
    if (chunk.appId !== appId || !active || chunk.seq <= lastSeq) return
    lastSeq = chunk.seq
    output.append(chunk.text)
  })

  return {
    id: slotId(index),
    get label() { return `Run: ${current()?.name ?? ''}` },
    get hidden() { return current() === null },
    el,
    subscribe: (cb) => { notify = cb },
    activate(on) {
      const was = active
      active = on
      if (on && !was && appId) void load(appId)
    }
  }
}

export function createConsole(host: PanelHost): PanelExtra & { subscribe: Subscribe } {
  const log = new OutputView()
  const input = h('input', { class: 'text-input dbg-repl', id: 'debug-repl', type: 'text', placeholder: 'Evaluate an expression', 'aria-label': 'Debug console input', autocomplete: 'off', spellcheck: 'false' })
  const el = h('div', { class: 'dbg-console', id: 'files-debug-console', role: 'tabpanel', hidden: true }, log.el, input)
  let notify: () => void = () => undefined
  const hasDebug = (): boolean => debugStore.apps.some((app) => app.folder === debugStore.folder && app.mode === 'debug' && app.status !== 'exited')

  debugStore.subscribe(() => notify())
  debugStore.onOutput((chunk) => {
    const app = debugStore.apps.find((entry) => entry.id === chunk.appId)
    if (app?.mode === 'debug') log.append(chunk.text)
  })
  input.addEventListener('keydown', (event) => {
    if (event.key !== 'Enter' || !input.value.trim()) return
    event.preventDefault()
    const expression = input.value.trim()
    input.value = ''
    const session = debugStore.session
    log.append(`> ${expression}\n`)
    if (!session || typeof api.debug?.evaluate !== 'function') {
      log.append('No debug session is running.\n')
      return
    }
    void api.debug.evaluate(session.id, debugStore.frameId, expression, 'repl').then((result) => log.append(`${result.error ? `Error: ${result.error}` : result.value}\n`)).catch((error: Error) => log.append(`Error: ${error.message}\n`))
  })
  void host

  return {
    id: CONSOLE_ID,
    label: 'Debug console',
    get hidden() { return !hasDebug() },
    el,
    subscribe: (cb) => { notify = cb },
    activate() { /* output arrives through the store */ }
  }
}

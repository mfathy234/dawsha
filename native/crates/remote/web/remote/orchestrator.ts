// The phone's view of the Orchestrator: a card on Sessions, and its own screen. Text goes in as text only.
import './orchestrator.css'

export interface OrchestratorHost {
  request<T>(path: string, init?: RequestInit): Promise<T>
  onUnpaired(): void
}

interface Badge { word: string; look: 'quiet' | 'working' | 'asks' | 'done' | 'failed' }
interface Task { title: string; sub: string; agent: string; letter: string; badge: Badge }
interface Question { id: string; text: string; options: string[]; pc: boolean }
interface Run {
  id: string
  project: string
  badge: Badge
  done: number
  all: number
  question: Question | null
  can: 'pause' | 'resume' | null
  now: Task[]
  next: Task[]
}

const BUSY_EVERY = 4000
const QUIET_EVERY = 15000
let host: OrchestratorHost | null = null
let entriesHost: HTMLElement | null = null
let runs: Run[] = []
let drawn = ''
let shown: string | null = null
let writing = false
let timer = 0
let notice = ''

function element<K extends keyof HTMLElementTagNameMap>(tag: K, className = '', text = ''): HTMLElementTagNameMap[K] {
  const made = document.createElement(tag)
  if (className) made.className = className
  if (text) made.textContent = text
  return made
}

function press(className: string, text: string, onClick: () => void): HTMLButtonElement {
  const made = element('button', className, text)
  made.type = 'button'
  made.addEventListener('click', onClick)
  return made
}

const badge = (value: Badge): HTMLElement => element('span', `orch-badge ${value.look}`, value.word)

function redraw(): void {
  drawn = ''
  draw()
}

async function load(): Promise<void> {
  window.clearTimeout(timer)
  if (!host || document.hidden) return
  try {
    const data = await host.request<{ runs?: Run[] }>('runs')
    runs = Array.isArray(data.runs) ? data.runs : []
  } catch (error) {
    if ((error as { status?: number }).status === 401) {
      runs = []
      draw()
      host.onUnpaired()
      return
    }
    notice = 'Dawsha is not answering. Trying again.'
  }
  draw()
  timer = window.setTimeout(() => { void load() }, runs.length ? BUSY_EVERY : QUIET_EVERY)
}

async function act(path: string, body: object): Promise<void> {
  notice = ''
  try {
    await host?.request(path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) })
    writing = false
  } catch (error) {
    notice = error instanceof Error ? error.message : 'That could not be done.'
  }
  drawn = ''
  await load()
}

function entries(): void {
  entriesHost?.replaceChildren(...runs.map((run) => {
    const entry = press('orch-entry', '', () => { shown = run.id; redraw() })
    const words = element('span', 'orch-words')
    words.append(element('strong', '', 'Orchestrator'), element('span', '', `${run.done} of ${run.all} done · ${run.project}`))
    entry.append(words, badge(run.badge))
    return entry
  }))
}

function rows(title: string, tasks: Task[]): HTMLElement[] {
  if (!tasks.length) return []
  return [element('h2', 'orch-section', title), ...tasks.map((task) => {
    const line = element('div', 'orch-task')
    const words = element('span', 'orch-words')
    words.append(element('strong', '', task.title), element('span', '', task.sub))
    line.append(element('span', `orch-agent ${task.agent}`, task.letter), words, badge(task.badge))
    return line
  })]
}

function question(run: Run, asked: Question): HTMLElement {
  const card = element('section', 'orch-question')
  card.append(element('p', 'orch-needs', 'Needs your answer'), element('p', 'orch-asks', asked.text))
  const answer = (text: string): void => {
    const word = text.trim().toLowerCase()
    const allowed = word === 'yes' ? true : word === 'no' ? false : undefined
    void act('runs/answer', { run: run.id, question: asked.id, answer: text, allowed })
  }
  // A yes that lets a task do more is given on the PC; the phone can still say no.
  if (asked.pc) {
    card.append(element('p', 'orch-asks', 'Answer this one on your PC to say yes.'))
    card.append(press('orch-option', 'No', () => answer('No')))
    return card
  }
  asked.options.forEach((option, at) => {
    card.append(press(at === 0 ? 'orch-option first' : 'orch-option', option, () => answer(option)))
  })
  if (!writing) {
    card.append(press('orch-option', 'Write an answer', () => { writing = true; redraw() }))
    return card
  }
  const box = element('textarea', 'orch-own')
  box.rows = 3
  box.maxLength = 2000
  box.setAttribute('aria-label', 'Your answer')
  card.append(box, press('orch-option first', 'Send', () => { if (box.value.trim()) answer(box.value.trim()) }))
  return card
}

function screen(run: Run): void {
  let page = document.querySelector<HTMLElement>('#orch-screen')
  if (!page) {
    page = element('div', 'orch-screen')
    page.id = 'orch-screen'
    page.setAttribute('role', 'dialog')
    page.setAttribute('aria-label', 'Orchestrator')
    document.body.append(page)
  }
  // A half-written answer survives the next refresh.
  const typed = page.querySelector<HTMLTextAreaElement>('.orch-own')?.value ?? ''
  const top = element('header', 'orch-top')
  const back = press('orch-back', '←', () => { shown = null; writing = false; redraw() })
  back.setAttribute('aria-label', 'Back')
  top.append(back, element('h1', '', 'Orchestrator'), badge(run.badge))
  const progress = element('div', 'orch-progress')
  progress.append(element('strong', '', `${run.done} of ${run.all} done`), element('span', '', run.project))
  const bar = element('progress', 'orch-bar')
  bar.max = Math.max(run.all, 1)
  bar.value = run.done
  const parts: HTMLElement[] = [top, progress, bar]
  if (notice) {
    const said = element('p', 'orch-notice', notice)
    said.setAttribute('role', 'status')
    parts.push(said)
  }
  if (run.question) parts.push(question(run, run.question))
  parts.push(...rows('Now', run.now), ...rows('Next', run.next))
  const can = run.can
  if (can) {
    parts.push(press('orch-foot', can === 'resume' ? 'Carry on' : 'Pause everything', () => {
      void act('runs/pause', { run: run.id, pause: can === 'pause' })
    }))
  }
  page.replaceChildren(...parts)
  const box = page.querySelector<HTMLTextAreaElement>('.orch-own')
  if (box) box.value = typed
}

function draw(): void {
  const next = JSON.stringify([runs, shown, writing, notice])
  if (next === drawn) return
  drawn = next
  entries()
  const run = runs.find((held) => held.id === shown)
  if (run) screen(run)
  else {
    shown = null
    document.querySelector('#orch-screen')?.remove()
  }
}

/** Starts reading once; the cards stand at the top of `root`. */
export function initOrchestrator(root: HTMLElement, from: OrchestratorHost): void {
  host = from
  entriesHost = element('div', 'orch-entries')
  root.prepend(entriesHost)
  document.addEventListener('visibilitychange', () => { void load() })
}

/** Reads again now, after pairing or coming back. */
export function refreshOrchestrator(): void {
  drawn = ''
  void load()
}

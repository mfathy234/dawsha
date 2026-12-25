// The phone's view of the Orchestrator. Plain script, kept apart from the built page; text goes in as text only.
(() => {
  'use strict'

  const BUSY_EVERY = 4000
  const QUIET_EVERY = 15000
  let runs = []
  let drawn = ''
  let shown = null
  let writing = false
  let timer = 0
  let notice = ''

  const api = () => new URL('./api/orchestrator', window.location.href).toString()

  function element(tag, className, text) {
    const made = document.createElement(tag)
    if (className) made.className = className
    if (text !== undefined) made.textContent = text
    return made
  }

  function press(className, text, onClick) {
    const made = element('button', className, text)
    made.type = 'button'
    made.addEventListener('click', onClick)
    return made
  }

  const badge = (value) => element('span', `orch-badge ${value.look}`, value.word)

  async function load() {
    window.clearTimeout(timer)
    if (document.visibilityState !== 'visible') return
    try {
      const response = await fetch(api(), { credentials: 'same-origin', cache: 'no-store' })
      const data = response.ok ? await response.json() : { runs: [] }
      runs = Array.isArray(data.runs) ? data.runs : []
    } catch {
      notice = 'Dawsha is not answering. Trying again.'
    }
    draw()
    timer = window.setTimeout(load, runs.length ? BUSY_EVERY : QUIET_EVERY)
  }

  async function act(body) {
    notice = ''
    try {
      const response = await fetch(api(), {
        method: 'POST',
        credentials: 'same-origin',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body)
      })
      const data = await response.json().catch(() => ({}))
      if (!response.ok) notice = typeof data.error === 'string' ? data.error : 'That could not be done.'
      else writing = false
    } catch {
      notice = 'Dawsha is not answering. Nothing was sent.'
    }
    drawn = ''
    await load()
  }

  function entries() {
    const host = document.querySelector('#sessions-view')
    if (!host) return
    let list = document.querySelector('#orch-entries')
    if (!list) {
      list = element('div', 'orch-entries')
      list.id = 'orch-entries'
      host.prepend(list)
    }
    list.replaceChildren(...runs.map((run) => {
      const entry = press('orch-entry', undefined, () => { shown = run.id; drawn = ''; draw() })
      const words = element('span', 'orch-words')
      words.append(element('strong', '', 'Orchestrator'), element('span', '', `${run.done} of ${run.all} done · ${run.project}`))
      entry.append(words, badge(run.badge))
      return entry
    }))
  }

  function rows(title, tasks) {
    if (!tasks.length) return []
    return [element('h2', 'orch-section', title), ...tasks.map((task) => {
      const line = element('div', 'orch-task')
      const words = element('span', 'orch-words')
      words.append(element('strong', '', task.title), element('span', '', task.sub))
      line.append(element('span', `orch-agent ${task.agent}`, task.letter), words, badge(task.badge))
      return line
    })]
  }

  function question(run) {
    const card = element('section', 'orch-question')
    const asked = run.question
    card.append(element('p', 'orch-needs', 'Needs your answer'), element('p', 'orch-asks', asked.text))
    const answer = (text) => act({ do: 'answer', run: run.id, question: asked.id, answer: text })
    asked.options.forEach((option, at) => {
      card.append(press(at === 0 ? 'orch-option first' : 'orch-option', option, () => answer(option)))
    })
    if (!writing) {
      card.append(press('orch-option', 'Write an answer', () => { writing = true; drawn = ''; draw() }))
      return card
    }
    const box = element('textarea', 'orch-own')
    box.rows = 3
    box.maxLength = 2000
    box.setAttribute('aria-label', 'Your answer')
    card.append(box, press('orch-option first', 'Send', () => { if (box.value.trim()) answer(box.value.trim()) }))
    return card
  }

  function screen(run) {
    let page = document.querySelector('#orch-screen')
    if (!page) {
      page = element('div', 'orch-screen')
      page.id = 'orch-screen'
      page.setAttribute('role', 'dialog')
      page.setAttribute('aria-label', 'Orchestrator')
      document.body.append(page)
    }
    const top = element('header', 'orch-top')
    const back = press('orch-back', '←', () => { shown = null; writing = false; drawn = ''; draw() })
    back.setAttribute('aria-label', 'Back')
    top.append(back, element('h1', '', 'Orchestrator'), badge(run.badge))
    const progress = element('div', 'orch-progress')
    progress.append(element('strong', '', `${run.done} of ${run.all} done`), element('span', '', run.project))
    const bar = element('progress', 'orch-bar')
    bar.max = Math.max(run.all, 1)
    bar.value = run.done
    const parts = [top, progress, bar]
    if (notice) {
      const said = element('p', 'orch-notice', notice)
      said.setAttribute('role', 'status')
      parts.push(said)
    }
    if (run.question) parts.push(question(run))
    parts.push(...rows('Now', run.now), ...rows('Next', run.next))
    if (run.can) parts.push(press('orch-foot', run.can === 'resume' ? 'Carry on' : 'Pause everything', () => act({ do: run.can, run: run.id })))
    page.replaceChildren(...parts)
  }

  function draw() {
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

  document.addEventListener('visibilitychange', load)
  load()
})()

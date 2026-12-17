import { AGENTS, agentLabel } from '../../shared/agents'
import { COMPARE_PROMPT_MAX } from '../../shared/compare'
import type { AgentKind, Project, RepoProbe } from '../../shared/types'
import { api } from '../api'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { installedAgent, startRelay } from '../relayActions'
import { agentMark } from './agentMark'
import { nextDialogId, present } from './dialogs'
import { selectMenu } from './selectMenu'
import './relay.css'

export interface RelayDialogOptions {
  projects: Project[]
  projectId: string
}

function field(label: string, id: string, control: HTMLElement): HTMLElement {
  return h('div', { class: 'field' }, h('label', { for: id, class: 'dialog-label' }, label), control)
}

function worktreeNote(probe: RepoProbe | null): string {
  if (!probe) return 'Checking the folder...'
  if (!probe.isRepo) return 'This folder is not a git repository, so every agent works in the project folder.'
  if (!probe.hasCommits) return 'This repository has no commits yet, so a worktree cannot start from HEAD.'
  return `Every agent that joins works in one new worktree${probe.branch ? ` made from ${probe.branch}` : ''}.`
}

export function relayDialog(options: RelayDialogOptions): Promise<boolean> {
  const id = nextDialogId()
  let probe: RepoProbe | null = null
  let busy = false
  let chosen: AgentKind = AGENTS.find((agent) => installedAgent(agent)) ?? AGENTS[0]
  const project = h('select', { class: 'rp-project field-select', id: `rly-project-${id}` })
  for (const item of options.projects) project.append(h('option', { value: item.id }, item.name))
  project.value = options.projectId
  const prompt = h('textarea', {
    class: 'text-input dialog-text',
    id: `rly-prompt-${id}`,
    rows: '4',
    maxlength: String(COMPARE_PROMPT_MAX),
    'aria-label': 'First message',
    placeholder: 'The login page redirects twice after sign-in, can you fix it?',
    spellcheck: 'false'
  })
  const worktree = h('input', { type: 'checkbox', id: `rly-worktree-${id}` })
  const full = h('input', { type: 'checkbox', id: `rly-full-${id}` })
  const note = h('p', { class: 'dialog-hint compare-note' })
  const error = h('pre', { class: 'compare-error', role: 'alert', hidden: true })
  const cancel = h('button', { class: 'btn ghost', type: 'button' }, 'Cancel')
  const submit = h('button', { class: 'btn primary', type: 'button', 'data-confirm': '' }, 'Start relay')
  const selected = (): Project | undefined => options.projects.find((item) => item.id === project.value)

  const cards = h('div', { class: 'relay-cards', role: 'radiogroup', 'aria-label': 'Start with' })
  const drawCards = (): void => {
    cards.replaceChildren(
      ...AGENTS.map((agent) => {
        const present_ = installedAgent(agent)
        const card = h(
          'button',
          { class: 'relay-card', type: 'button', role: 'radio', 'aria-checked': String(agent === chosen), 'data-agent': agent, disabled: !present_ || busy, onClick: () => {
            chosen = agent
            drawCards()
          } },
          h('span', { class: 'relay-card-name' }, agentMark(agent), agentLabel(agent)),
          h('span', { class: 'relay-card-note' }, present_ ? 'Installed' : 'Not installed')
        )
        return card
      })
    )
  }
  drawCards()

  const dialog = h(
    'div',
    { class: 'dialog compare-dialog relay-dialog', role: 'dialog', 'aria-modal': 'true', 'aria-label': 'New relay chat' },
    h('h2', { class: 'relay-title' }, icon(ICONS.relay), 'New relay chat'),
    h('p', { class: 'dialog-hint' }, 'One chat, one active agent at a time. Switch to another agent whenever you like and the chat comes with it.'),
    field('Project', project.id, selectMenu(project)),
    h('div', { class: 'field' }, h('span', { class: 'dialog-label' }, 'Start with'), cards, h('p', { class: 'dialog-hint' }, 'You can switch to any installed agent later.')),
    field('First message', prompt.id, prompt),
    h('label', { class: 'compare-check', for: worktree.id }, worktree, 'Start in a new git worktree'),
    note,
    h('label', { class: 'compare-check', for: full.id }, full, 'Full access for every agent that joins'),
    error,
    h('div', { class: 'dialog-actions' }, cancel, submit)
  )
  const shown = present<boolean>(dialog, false, prompt)

  const refresh = (): void => {
    note.textContent = worktreeNote(probe)
    const usable = probe?.isRepo === true && probe.hasCommits
    worktree.disabled = !usable || busy
    if (!usable) worktree.checked = false
    submit.disabled = busy || probe === null
  }
  const probeProject = async (): Promise<void> => {
    probe = null
    refresh()
    const current = selected()
    if (!current) return
    const result = await api.compareProbe(current.folder)
    if (selected() !== current) return
    probe = result
    refresh()
  }
  const setBusy = (value: boolean): void => {
    busy = value
    for (const control of [project, prompt, full, cancel, submit]) control.disabled = value
    submit.textContent = value ? 'Starting...' : 'Start relay'
    drawCards()
    refresh()
  }
  const showError = (message: string | null): void => {
    error.textContent = message ?? ''
    error.hidden = message === null
  }

  project.addEventListener('change', () => void probeProject())
  prompt.addEventListener('input', () => showError(null))
  cancel.addEventListener('click', () => shown.finish(false))
  submit.addEventListener('click', async () => {
    const text = prompt.value.trim()
    if (text === '') return showError('Enter the first message of the chat.')
    const current = selected()
    if (!current) return showError('Choose a project.')
    if (!installedAgent(chosen)) return showError(`${agentLabel(chosen)} is not installed. Choose another agent.`)
    showError(null)
    const useWorktree = worktree.checked && !worktree.disabled
    setBusy(true)
    const result = await startRelay({ projectId: current.id, agent: chosen, prompt: text, worktree: useWorktree, fullAccess: full.checked })
    setBusy(false)
    if (result.ok) return shown.finish(true)
    showError(result.error)
  })
  void probeProject()
  return shown.result
}

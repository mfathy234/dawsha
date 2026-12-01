import {
  branchLabel,
  branchOptionLabel,
  candidateDetail,
  cleanupPlan,
  cleanupTitle,
  emptyText,
  removeLabel,
  CLEANUP_INTRO,
  type CleanupCandidate,
  type CleanupListResult,
  type CleanupPlan
} from '../../shared/worktreeCleanup'
import { badgesOf, FILTERS, filterCount, initialTicks, isRemovable, tickedAll, toggled, visibleCandidates, type WorktreeFilter } from '../../shared/worktreeHealth'
import { h } from '../dom'
import { nextDialogId, present } from './dialogs'
import './worktreeCleanup.css'

export interface CleanupChoice {
  plan: CleanupPlan
  candidates: CleanupCandidate[]
}

export interface CleanupDialogHost {
  project: string
  candidates: CleanupCandidate[]
  /** Lists the worktrees again after fetching, because the user pressed Refresh. */
  refresh(): Promise<CleanupListResult>
  now?: number
}

const folderName = (path: string): string => path.replace(/[\\/]+$/, '').split(/[\\/]/).pop() ?? path

function buildRow(candidate: CleanupCandidate, ticked: boolean, now: number): { row: HTMLElement; box: HTMLInputElement } {
  const box = h('input', { type: 'checkbox', class: 'wtc-box', checked: ticked, disabled: !isRemovable(candidate), 'data-path': candidate.path }) as HTMLInputElement
  const badges = badgesOf(candidate).map((badge) => h('span', { class: `wtc-badge ${badge.tone}` }, badge.label))
  const row = h(
    'label',
    { class: `wtc-row${candidate.inUse ? ' in-use' : ''}`, title: candidate.path },
    box,
    h('span', { class: 'wtc-main' }, h('span', { class: 'wtc-name' }, branchLabel(candidate)), h('span', { class: 'wtc-folder' }, folderName(candidate.path))),
    h('span', { class: 'wtc-badges' }, ...badges),
    h('span', { class: 'wtc-detail' }, candidateDetail(candidate, now))
  )
  return { row, box }
}

/**
 * Lists a project's worktrees with badges, filters and a tick each. Safe rows start ticked, risky ones never do.
 * Resolves with what is ticked when the danger button is pressed, or null on Cancel.
 */
export function worktreeCleanupDialog(host: CleanupDialogHost): Promise<CleanupChoice | null> {
  const id = nextDialogId()
  const now = host.now ?? Date.now()
  let candidates = host.candidates
  let ticks = initialTicks(candidates)
  let filter: WorktreeFilter = 'all'
  const title = h('h2', { id: `dlg-title-${id}` }, cleanupTitle(host.project))
  const note = h('p', { id: `dlg-body-${id}`, class: 'wtc-note' }, CLEANUP_INTRO)
  const filterButtons = FILTERS.map((entry) => h('button', { class: 'seg-btn', type: 'button', 'data-filter': entry.id, 'aria-pressed': 'false' }))
  const refresh = h('button', { class: 'btn ghost', type: 'button', 'data-refresh': '' }, 'Refresh')
  const all = h('input', { type: 'checkbox', class: 'wtc-box', 'aria-label': 'Select every worktree shown' }) as HTMLInputElement
  const status = h('p', { class: 'wtc-status', role: 'status' })
  const list = h('div', { class: 'wtc-list' })
  const branchBox = h('input', { type: 'checkbox', id: `wtc-branches-${id}` }) as HTMLInputElement
  const branchText = h('span', {})
  const branchLabelEl = h('label', { class: 'wtc-opt', for: branchBox.id }, branchBox, branchText)
  const cancel = h('button', { class: 'btn ghost', type: 'button' }, 'Cancel')
  const confirm = h('button', { class: 'btn danger', type: 'button', 'data-confirm': '' })
  const dialog = h(
    'div',
    { class: 'dialog wtc-dialog', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': `dlg-title-${id}`, 'aria-describedby': `dlg-body-${id}` },
    title,
    note,
    h('div', { class: 'wtc-tools' }, all, h('div', { class: 'seg', role: 'group', 'aria-label': 'Show' }, ...filterButtons), refresh),
    status,
    list,
    branchLabelEl,
    h('div', { class: 'dialog-actions' }, cancel, confirm)
  )
  const shown = present<CleanupChoice | null>(dialog, null, cancel)
  const current = (): CleanupPlan => cleanupPlan(candidates, ticks, branchBox.checked)

  const syncFooter = (): void => {
    const plan = current()
    confirm.textContent = removeLabel(plan.items.length)
    confirm.disabled = plan.items.length === 0
    branchBox.disabled = plan.mergedBranches.length === 0
    if (branchBox.disabled) branchBox.checked = false
    branchText.textContent = branchOptionLabel(plan.mergedBranches)
    const shownRows = visibleCandidates(candidates, filter).filter(isRemovable)
    all.disabled = shownRows.length === 0
    all.checked = shownRows.length > 0 && shownRows.every((row) => ticks.has(row.path))
  }
  const renderRows = (): void => {
    const rows = visibleCandidates(candidates, filter)
    list.replaceChildren(
      ...(rows.length === 0
        ? [h('p', { class: 'wtc-empty' }, candidates.length === 0 ? emptyText(host.project) : 'No worktrees match this filter.')]
        : rows.map((candidate) => {
            const built = buildRow(candidate, ticks.has(candidate.path), now)
            built.box.addEventListener('change', () => {
              ticks = toggled(ticks, candidate.path, built.box.checked)
              syncFooter()
            })
            return built.row
          }))
    )
  }
  const syncFilters = (): void => {
    FILTERS.forEach((entry, at) => {
      filterButtons[at].textContent = `${entry.label} ${filterCount(candidates, entry.id)}`
      filterButtons[at].classList.toggle('on', entry.id === filter)
      filterButtons[at].setAttribute('aria-pressed', String(entry.id === filter))
    })
  }
  const redraw = (): void => {
    syncFilters()
    renderRows()
    syncFooter()
  }

  FILTERS.forEach((entry, at) =>
    filterButtons[at].addEventListener('click', () => {
      filter = entry.id
      redraw()
    })
  )
  all.addEventListener('change', () => {
    ticks = tickedAll(ticks, visibleCandidates(candidates, filter), all.checked)
    redraw()
  })
  refresh.addEventListener('click', () => {
    refresh.disabled = true
    status.textContent = 'Fetching from the remote...'
    void host.refresh().then((result) => {
      refresh.disabled = false
      if (!result.ok) {
        status.textContent = result.error
        return
      }
      const known = new Set(candidates.map((candidate) => candidate.path))
      const fresh = initialTicks(result.candidates.filter((candidate) => !known.has(candidate.path)))
      const kept = [...ticks].filter((path) => result.candidates.some((candidate) => candidate.path === path && isRemovable(candidate)))
      candidates = result.candidates
      ticks = new Set([...kept, ...fresh])
      status.textContent = result.fetchError ? `Could not fetch: ${result.fetchError}` : 'Up to date with the remote.'
      redraw()
    })
  })
  branchBox.addEventListener('change', syncFooter)
  cancel.addEventListener('click', () => shown.finish(null))
  confirm.addEventListener('click', () => shown.finish({ plan: current(), candidates }))
  redraw()
  return shown.result
}

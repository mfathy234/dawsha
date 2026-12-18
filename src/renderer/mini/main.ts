import '../styles.css'
import './mini.css'
import { MINI_FOLDED_HEIGHT, type MiniApi, type MiniSession, type MiniSnapshot } from '../../shared/miniWindow'
import { miniGroups, pipSummary } from '../../shared/miniPip'
import { h, iconButton } from '../dom'
import { ICONS } from '../icons'
import { CardView } from './card'
import { DetailView } from './detail'
import { enter, flip, leave, slide } from './motion'
import { PipFace } from './pip'
import { setText, tile, type MiniHost } from './parts'
import { StartForm } from './start'

declare global { interface Window { miniApi: MiniApi } }
const api = window.miniApi
const root = document.getElementById('mini')!
const soundIcon = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><path d="M4 9v6h4l5 4V5L8 9zM17 8a6 6 0 0 1 0 8"/></svg>'

type Mode = 'folded' | 'empty' | 'list' | 'detail' | 'start'
let snapshot: MiniSnapshot | null = null
let selected: string | null = null
let signature = ''
let mode: Mode | null = null
let shownId: string | null = null
let headerKey = ''
let listScroll = 0
const cards = new Map<string, CardView>()
let menu: HTMLElement | null = null
let detailView: DetailView | null = null
let starting = false
let header = h('header', { class: 'mini-header' })
const content = h('div', { class: 'mini-content' })
const ghosts = h('div', { class: 'mini-ghosts', 'aria-hidden': 'true' })
root.replaceChildren(header, content)

const select = (id: string | null): void => { selected = id; starting = false; draw() }
const setStarting = (value: boolean): void => { starting = value; draw() }
const host: MiniHost = {
  open: s => api.action({ kind: 'open', paneId: s.paneId }),
  select: id => select(id),
  review: s => api.action({ kind: 'review', paneId: s.paneId }),
  answer: (s, allow) => { if (s.permission) api.action({ kind: 'answer', paneId: s.paneId, allow, prompt: s.permission.prompt }) },
  send: (s, text) => api.action({ kind: 'send', paneId: s.paneId, text }),
  hide: s => api.action({ kind: 'hide', paneId: s.paneId }),
  unhide: () => api.action({ kind: 'unhide' }),
  switchAgent: (s, agent) => api.action({ kind: 'switch', paneId: s.paneId, agent })
}

const needsHead = h('h2', { class: 'mini-group', 'data-group': 'needs' })
const workingHead = h('h2', { class: 'mini-group', 'data-group': 'working' })
const idleToggle = h('button', { type: 'button', class: 'mini-group-toggle', onClick: () => api.action({ kind: 'idle' }) })
const idleHead = h('h2', { class: 'mini-group', 'data-group': 'idle' }, idleToggle)
const groupChip = (name: string, count: number): HTMLElement[] => [h('span', { class: 'mini-group-name' }, name), h('span', { class: 'mini-chip' }, String(count))]
const pipFace = new PipFace(44)
const pipHead = h('strong', { dir: 'auto' })
const pipDetail = h('span', { dir: 'auto' })
const pipBar = h('button', { type: 'button', class: 'mini-pipbar' }, pipFace.el, h('span', { class: 'mini-pipbar-text' }, pipHead, pipDetail))
let pipTarget: string | null = null
pipBar.addEventListener('click', () => {
  const session = snapshot?.sessions.find(s => s.paneId === pipTarget)
  if (session) host.open(session)
})

function drawPipBar(): void {
  const wanted = !!snapshot && mode === 'list' && !snapshot.compact
  if (!wanted || !snapshot) { pipBar.remove(); return }
  const summary = pipSummary(snapshot.sessions)
  pipTarget = summary.paneId
  setText(pipHead, summary.headline)
  setText(pipDetail, summary.detail)
  pipDetail.hidden = summary.detail === ''
  pipBar.disabled = summary.paneId === null
  pipBar.setAttribute('aria-label', [summary.headline, summary.detail, summary.paneId ? 'Open it' : ''].filter(Boolean).join(' '))
  pipBar.dataset.mood = snapshot.pip?.mood ?? 'none'
  pipFace.el.hidden = !snapshot.pip
  if (snapshot.pip) pipFace.update(snapshot.pip)
  if (pipBar.parentElement !== root) root.insertBefore(pipBar, content)
}

function closeMenu(): void {
  if (!menu) return
  menu.remove()
  menu = null
  fitContent()
}

function openMenu(anchor: HTMLElement): void {
  if (!snapshot) return
  if (menu) { closeMenu(); return }
  const item = (label: string, checked: boolean, kind: 'compact' | 'idle'): HTMLElement =>
    h('button', { type: 'button', role: 'menuitemcheckbox', 'aria-checked': String(checked), class: 'mini-menu-item', onClick: () => { closeMenu(); api.action({ kind }) } },
      h('span', { class: 'mini-menu-check', 'aria-hidden': 'true' }, checked ? '✓' : ''), label)
  menu = h('div', { class: 'mini-menu', role: 'menu', 'aria-label': 'Mini window options' },
    item('Compact view', snapshot.compact, 'compact'), item('Show idle sessions', snapshot.idleOpen, 'idle'))
  menu.addEventListener('keydown', event => {
    if (event.key !== 'Escape') return
    event.preventDefault()
    event.stopPropagation()
    closeMenu()
    anchor.focus({ preventScroll: true })
  })
  root.append(menu)
  menu.querySelector<HTMLElement>('button')?.focus({ preventScroll: true })
  fitContent()
}
document.addEventListener('pointerdown', event => { if (menu && !menu.contains(event.target as Node) && !(event.target as HTMLElement).closest?.('[aria-label="Window options"]')) closeMenu() })
window.addEventListener('blur', closeMenu)

const hiddenCountText = h('span', {})
const hiddenLine = h('div', { class: 'mini-hidden-line', hidden: true }, hiddenCountText, h('span', { 'aria-hidden': 'true' }, '·'),
  h('button', { type: 'button', class: 'mini-link', onClick: () => host.unhide() }, 'Show'))
const emptyText = h('p', {}, 'No sessions open')

function drawHiddenLine(): void {
  const count = snapshot?.hiddenCount ?? 0
  const wanted = !!snapshot && !snapshot.folded && !starting && !selected && count > 0
  if (hiddenCountText.textContent !== `${count} hidden`) hiddenCountText.textContent = `${count} hidden`
  hiddenLine.querySelector('button')!.setAttribute('aria-label', `Show ${count} hidden session${count === 1 ? '' : 's'}`)
  hiddenLine.hidden = !wanted
  if (!wanted) { hiddenLine.remove(); return }
  if (hiddenLine.parentElement !== content || hiddenLine.nextElementSibling !== ghosts) content.insertBefore(hiddenLine, ghosts.parentElement ? ghosts : null)
  emptyText.textContent = snapshot!.sessions.length === 0 ? 'No sessions shown' : 'No sessions open'
}

function fitContent(): void {
  if (!snapshot) return
  if (snapshot.folded) { api.resize(MINI_FOLDED_HEIGHT); return }
  const css = getComputedStyle(root)
  const blocks = Array.from(root.children).filter((child): child is HTMLElement => child instanceof HTMLElement && child !== content && !child.classList.contains('mini-menu'))
  const children = Array.from(content.children).filter(child => child !== ghosts) as HTMLElement[]
  const gap = parseFloat(getComputedStyle(content).rowGap) || 0
  const inner = children.reduce((height, child) => height + child.offsetHeight, 0) + Math.max(0, children.length - 1) * gap
  const rowGap = parseFloat(css.rowGap) || 0
  const total = blocks.reduce((height, block) => height + block.offsetHeight, 0) + inner + rowGap * blocks.length
  const menuNeeds = menu ? menu.offsetTop + menu.offsetHeight + 8 : 0
  api.resize(Math.max(menuNeeds, parseFloat(css.paddingTop) + parseFloat(css.paddingBottom) + total))
}

const summaryKey = (): string => snapshot ? JSON.stringify(pipSummary(snapshot.sessions)) : ''

/** In compact mode, where the Pip bar is gone, a small Pip in the header says the same and opens the same session. */
function tinyPip(): HTMLElement {
  const summary = pipSummary(snapshot!.sessions)
  const face = new PipFace(26)
  face.update(snapshot!.pip!)
  const button = h('button', { type: 'button', class: 'mini-tiny-pip', title: [summary.headline, summary.detail].filter(Boolean).join(' '), 'aria-label': [summary.headline, summary.detail].filter(Boolean).join(' '), onClick: () => {
    const target = snapshot?.sessions.find(candidate => candidate.paneId === summary.paneId)
    if (target) host.open(target)
  } }, face.el)
  button.dataset.mood = snapshot!.pip!.mood
  return button
}

function menuButton(): HTMLElement {
  const button = iconButton('Window options', ICONS.more, () => openMenu(button))
  button.setAttribute('aria-haspopup', 'menu')
  return button
}

function drawHeader(session: MiniSession | undefined): void {
  if (!snapshot) return
  const count = snapshot.sessions.length
  const needs = snapshot.sessions.filter(s => s.state === 'needs').length
  const key = JSON.stringify([snapshot.folded, snapshot.sound, snapshot.compact, snapshot.idleOpen, snapshot.pip, summaryKey(), starting, session?.paneId, count, needs,
    (snapshot.folded ? snapshot.sessions.slice(0, 3) : session ? snapshot.sessions : []).map(s => [s.paneId, s.title, s.agent])])
  if (key === headerKey) return
  headerKey = key
  const active = header.contains(document.activeElement) ? document.activeElement as HTMLElement : null
  const label = active?.getAttribute('aria-label') ?? null
  const next = h('header', { class: 'mini-header' })
  if (snapshot.folded) {
    const countLabel = `${count} session${count === 1 ? '' : 's'}${needs ? `, ${needs} needs you` : ''}`
    next.append(h('div', { class: 'mini-stacked', 'aria-hidden': 'true' }, ...snapshot.sessions.slice(0, 3).map(s => tile(s, 24))), h('span', { class: 'mini-fold-label' }, countLabel))
  } else if (session) {
    next.append(iconButton('Back to all sessions', ICONS.prev, () => select(null)),
      h('nav', { class: 'mini-switch', 'aria-label': 'Other sessions' }, ...snapshot.sessions.filter(s => s.paneId !== session.paneId).map(s =>
        h('button', { type: 'button', 'aria-label': s.title, title: s.title, onClick: () => select(s.paneId) }, tile(s, 24)))),
      iconButton('Open in Dawsha', ICONS.maximize, () => host.open(session)))
  } else if (starting) {
    next.append(iconButton('Back to all sessions', ICONS.prev, () => setStarting(false)), h('h1', {}, 'New session'), h('span', { class: 'mini-spacer' }))
  } else {
    if (snapshot.compact && snapshot.pip) next.append(tinyPip())
    next.append(h('h1', {}, 'Sessions'), h('span', { class: 'mini-chip mini-count' }, String(count)))
    if (needs) next.append(h('span', { class: 'mini-chip mini-needs' }, `${needs} needs you`))
    next.append(h('span', { class: 'mini-spacer' }))
  }
  if (!snapshot.folded && !starting && !session) next.append(iconButton('Start a session', ICONS.plus, () => setStarting(true)))
  next.append(
    iconButton(snapshot.sound ? 'Sound on' : 'Sound off', soundIcon, () => api.action({ kind: 'sound' })),
    ...(snapshot.folded || session || starting ? [] : [menuButton()]),
    iconButton(snapshot.folded ? 'Unfold' : 'Fold', snapshot.folded ? ICONS.chevronDown : ICONS.chevronUp, () => api.action({ kind: 'fold' })),
    iconButton('Close mini window', ICONS.close, () => api.action({ kind: 'close' })))
  header.replaceWith(next)
  header = next
  if (active) ((label ? Array.from(next.querySelectorAll<HTMLElement>('button')).find(b => b.getAttribute('aria-label') === label) : null) ?? next.querySelector<HTMLElement>('button'))?.focus({ preventScroll: true })
}

/** The sessions that show, in order, with a heading before each group. The Idle group folds, unless nothing else is on the list. */
function listItems(sessions: readonly MiniSession[]): { shown: MiniSession[]; items: HTMLElement[] } {
  const groups = miniGroups(sessions)
  const alone = groups.needs.length + groups.working.length === 0
  const idleOpen = alone || !!snapshot?.idleOpen
  const shown: MiniSession[] = [...groups.needs, ...groups.working, ...(idleOpen ? groups.idle : [])]
  const items: HTMLElement[] = []
  const section = (head: HTMLElement, list: readonly MiniSession[]): void => { if (list.length) items.push(head, ...list.map(s => cards.get(s.paneId)!.el)) }
  needsHead.replaceChildren(...groupChip('Needs you', groups.needs.length))
  workingHead.replaceChildren(...groupChip('Working', groups.working.length))
  idleToggle.replaceChildren(h('span', { class: 'mini-group-caret', 'aria-hidden': 'true' }, idleOpen ? '▾' : '▸'), ...groupChip('Idle', groups.idle.length), h('span', { class: 'mini-group-action' }, alone ? '' : idleOpen ? 'Hide' : 'Show'))
  idleToggle.setAttribute('aria-expanded', String(idleOpen))
  idleToggle.setAttribute('aria-label', `${idleOpen ? 'Hide' : 'Show'} ${groups.idle.length} idle session${groups.idle.length === 1 ? '' : 's'}`)
  idleToggle.disabled = alone
  section(needsHead, groups.needs)
  section(workingHead, groups.working)
  if (groups.idle.length) { items.push(idleHead); if (idleOpen) items.push(...groups.idle.map(s => cards.get(s.paneId)!.el)) }
  return { shown, items }
}

function syncCards(sessions: readonly MiniSession[], animate: boolean): void {
  const before = new Map<string, number>()
  const offsets = new Map<string, number>()
  if (animate) for (const [id, view] of cards) if (view.el.parentElement === content) { before.set(id, view.el.getBoundingClientRect().top); offsets.set(id, view.el.offsetTop) }
  const ids = new Set(sessions.map(s => s.paneId))
  for (const [id, view] of cards) {
    if (ids.has(id)) continue
    cards.delete(id)
    if (animate && view.el.parentElement === content) {
      view.el.style.top = `${offsets.get(id) ?? 0}px`
      view.el.classList.add('mini-ghost')
      view.el.setAttribute('inert', '')
      ghosts.append(view.el)
      leave(view.el)
    } else view.el.remove()
  }
  const fresh = new Set<CardView>()
  for (const session of sessions) {
    const held = cards.get(session.paneId)
    if (held) held.update(session, animate)
    else {
      const view = new CardView(session, host)
      cards.set(session.paneId, view)
      fresh.add(view)
    }
  }
  const { shown, items } = listItems(sessions)
  const visible = new Set(items)
  for (const view of cards.values()) if (!visible.has(view.el) && view.el.parentElement === content) view.el.remove()
  for (const head of [needsHead, workingHead, idleHead]) if (!visible.has(head) && head.parentElement === content) head.remove()
  let cursor: Element | null = content.firstElementChild
  for (const item of items) {
    if (item === cursor) cursor = cursor.nextElementSibling
    else content.insertBefore(item, cursor)
  }
  if (!ghosts.parentElement) content.append(ghosts)
  if (!animate) return
  const moved = new Map<string, HTMLElement>()
  for (const session of shown) {
    const view = cards.get(session.paneId)!
    moved.set(session.paneId, view.el)
    if (fresh.has(view)) enter(view.el)
  }
  flip(moved, before)
}

function rebuild(next: Mode, session: MiniSession | undefined, previous: Mode | null): void {
  if (previous === 'list') listScroll = content.scrollTop
  detailView?.dispose()
  detailView = null
  content.replaceChildren()
  ghosts.replaceChildren()
  const slideFrom = next === 'detail' ? 'end' : 'start'
  const fade = previous === 'list' || previous === 'detail' || previous === 'start'
  if (next === 'detail' && session) {
    detailView = new DetailView(session, host)
    content.append(detailView.el)
    content.scrollTop = 0
    if (fade) slide(detailView.el, slideFrom)
  } else if (next === 'list' && snapshot) {
    for (const [cardId, view] of cards) if (!snapshot.sessions.some(s => s.paneId === cardId)) { view.el.remove(); cards.delete(cardId) }
    syncCards(snapshot.sessions, false)
    content.scrollTop = listScroll
    if (fade) slide(content, slideFrom)
  } else if (next === 'start' && snapshot) {
    const form = new StartForm(snapshot.start, { start: (projectId, agent, text) => { api.action({ kind: 'start', projectId, agent, text }); setStarting(false) }, cancel: () => setStarting(false) })
    content.append(form.el)
    if (fade || previous === 'empty') slide(form.el, 'end')
  } else if (next === 'empty') {
    content.append(h('div', { class: 'mini-empty' }, emptyText, h('button', { type: 'button', onClick: () => api.action({ kind: 'new' }) }, 'New session')))
  }
}

function draw(): void {
  if (!snapshot) return
  const session = snapshot.sessions.find(s => s.paneId === selected)
  if (!session) selected = null
  const key = JSON.stringify([snapshot, selected, starting])
  if (key === signature) return
  signature = key
  const hadFocus = root.contains(document.activeElement)
  root.classList.toggle('mini-folded', snapshot.folded)
  root.classList.toggle('mini-compact', snapshot.compact)
  drawHeader(session)
  const next: Mode = snapshot.folded ? 'folded' : starting ? 'start' : session ? 'detail' : snapshot.sessions.length ? 'list' : 'empty'
  const id = next === 'detail' ? session!.paneId : null
  if (next !== mode || id !== shownId) {
    const previous = mode
    mode = next
    shownId = id
    rebuild(next, session, previous)
  } else if (next === 'detail' && session) detailView?.update(session)
  else if (next === 'list') syncCards(snapshot.sessions, true)
  drawHiddenLine()
  drawPipBar()
  if (hadFocus && !root.contains(document.activeElement)) header.querySelector<HTMLElement>('button')?.focus({ preventScroll: true })
  fitContent()
}

function update(next: MiniSnapshot): void {
  snapshot = next
  for (const [name, value] of Object.entries(next.theme)) document.documentElement.style.setProperty(name, value)
  document.documentElement.dataset.kind = next.kind
  draw()
}
let pushed = false
api.onSnapshot(value => { pushed = true; update(value) })
void api.get().then(value => { if (value && !pushed) update(value) })
root.addEventListener('keydown', event => { if (event.key === 'Escape' && selected) { event.preventDefault(); select(null) } })
new ResizeObserver(fitContent).observe(root)

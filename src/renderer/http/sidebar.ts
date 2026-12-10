import type { HistoryEntry } from '../../shared/http/types'
import { h, icon } from '../dom'
import { callerName, clockTime, dayLabel, formatMs, methodClass, methodShort, pathOf, statusTone } from './format'
import { HX } from './httpIcons'
import { deleteItem, duplicateRequest, moveItem, newCollection, newFolder, openDraft, openSaved, projectChoices, projectName, renameItem, switchProject } from './httpWorkspace'
import { httpUi, currentTab } from './httpState'
import { openImportMenu, exportCollectionTo } from './importMenu'
import { openMenu, type MenuEntry } from './menus'
import { region } from './region'
import { requestFromHistory } from './historyRequest'
import { cachedResponse, loadStoredResponse, storedResponseView } from './storedResponse'
import { flattenCollections, type DropWhere, type TreeRow } from './treeModel'
import { hxGhost, hxIconButton } from './ui'
import { blankRequest } from './requestModel'
import { savedTabId } from './tabsModel'

let dragging: { id: string; collectionId: string } | null = null

function rowMenu(row: TreeRow, anchor: Element): void {
  const entries: MenuEntry[] = []
  if (row.kind === 'collection') {
    entries.push({ label: 'New request', onSelect: () => newRequestIn(row.collectionId, null) }, { label: 'New folder', onSelect: () => void newFolder(row.collectionId, null) }, { label: 'Export as Postman collection…', onSelect: () => void exportCollectionTo(row.collectionId) })
  } else if (row.kind === 'folder') {
    entries.push({ label: 'New request', onSelect: () => newRequestIn(row.collectionId, row.id) }, { label: 'New folder', onSelect: () => void newFolder(row.collectionId, row.id) })
  } else entries.push({ label: 'Open', onSelect: () => openSaved(row.collectionId, row.id) }, { label: 'Duplicate', onSelect: () => void duplicateRequest(row.collectionId, row.id) })
  entries.push({ label: 'Rename…', onSelect: () => void renameItem(row.kind, row.collectionId, row.id, row.name) })
  entries.push({ separator: true }, { label: `Delete ${row.name}…`, tone: 'danger', onSelect: () => void deleteItem(row.kind, row.collectionId, row.id, row.name) })
  openMenu(anchor, entries, 220)
}

function newRequestIn(collectionId: string, parentId: string | null): void {
  openDraft(blankRequest(), { collectionId: null, parentId })
  const tab = currentTab()
  if (tab) httpUi.set((state) => ({ tabs: { ...state.tabs, tabs: state.tabs.tabs.map((entry) => (entry.id === tab.id ? { ...entry, collectionId, parentId } : entry)) } }), 'tabs', 'request')
}

function dropWhere(event: DragEvent, row: TreeRow, el: HTMLElement): DropWhere {
  const box = el.getBoundingClientRect()
  const ratio = (event.clientY - box.top) / Math.max(1, box.height)
  if (row.kind === 'request') return ratio < 0.5 ? 'before' : 'after'
  return ratio < 0.25 && row.kind === 'folder' ? 'before' : ratio > 0.75 && row.kind === 'folder' && !row.open ? 'after' : 'into'
}

function treeNode(row: TreeRow, activeId: string | null): HTMLElement {
  const toggle = (): void => {
    const closed = new Set(httpUi.state.closed)
    if (closed.has(row.id)) closed.delete(row.id)
    else closed.add(row.id)
    httpUi.set({ closed }, 'side')
  }
  const isRequest = row.kind === 'request'
  const active = isRequest && activeId === savedTabId(row.collectionId, row.id)
  const more = h('span', { class: 'hx-node-more', role: 'button', tabindex: '0', 'aria-label': `Actions for ${row.name}`, title: 'Actions', onClick: (event: Event) => { event.stopPropagation(); rowMenu(row, event.currentTarget as Element) }, onKeydown: (event: Event) => { if ((event as KeyboardEvent).key === 'Enter') rowMenu(row, event.currentTarget as Element) } }, icon(HX.more))
  const node = h(
    'div',
    { class: `hx-node${row.kind === 'collection' ? ' coll' : ''}${active ? ' on' : ''}`, role: 'treeitem', tabindex: '0', 'aria-level': String(row.depth + 1), 'aria-expanded': isRequest ? undefined : String(row.open), 'aria-label': row.name, 'data-node': row.id, style: `padding-inline-start:${8 + row.depth * 14}px`, draggable: row.kind !== 'collection' ? 'true' : undefined,
      onClick: () => (isRequest ? openSaved(row.collectionId, row.id) : toggle()),
      onKeydown: (event: Event) => { const key = (event as KeyboardEvent).key; if (key === 'Enter' || key === ' ') { event.preventDefault(); if (isRequest) openSaved(row.collectionId, row.id); else toggle() } },
      onContextmenu: (event: Event) => { event.preventDefault(); rowMenu(row, node) } },
    isRequest ? null : h('span', { class: `hx-chev${row.open ? '' : ' closed'}` }, icon(HX.chev)),
    isRequest ? h('span', { class: `hx-mt ${methodClass(row.requestKind === 'graphql' ? 'GQL' : row.requestKind === 'websocket' ? 'WS' : (row.method ?? 'GET'))}` }, methodShort(row.method ?? 'GET', row.requestKind)) : null,
    h('span', { class: 'hx-nm', dir: 'auto' }, row.name),
    more,
    isRequest && row.examples ? h('span', { class: 'hx-meta' }, `${row.examples} ex`) : null
  )
  node.addEventListener('dragstart', (event) => {
    dragging = { id: row.id, collectionId: row.collectionId }
    event.dataTransfer?.setData('text/plain', row.name)
    if (event.dataTransfer) event.dataTransfer.effectAllowed = 'move'
  })
  node.addEventListener('dragend', () => { dragging = null; document.querySelectorAll('.hx-node[class*="drop-"]').forEach((el) => el.classList.remove('drop-before', 'drop-after', 'drop-into')) })
  node.addEventListener('dragover', (event) => {
    if (!dragging || dragging.collectionId !== row.collectionId || dragging.id === row.id) return
    event.preventDefault()
    const where = dropWhere(event, row, node)
    node.classList.remove('drop-before', 'drop-after', 'drop-into')
    node.classList.add(`drop-${where}`)
  })
  node.addEventListener('dragleave', () => node.classList.remove('drop-before', 'drop-after', 'drop-into'))
  node.addEventListener('drop', (event) => {
    if (!dragging || dragging.collectionId !== row.collectionId) return
    event.preventDefault()
    const where = dropWhere(event, row, node)
    node.classList.remove('drop-before', 'drop-after', 'drop-into')
    void moveItem(row.collectionId, dragging.id, row.id, where)
    dragging = null
  })
  return node
}

function collectionsPane(): HTMLElement[] {
  const { workspace, closed, filter, tabs } = httpUi.state
  const rows = flattenCollections(workspace?.collections ?? [], closed, filter)
  const search = h('input', { type: 'text', value: filter, placeholder: 'Find requests', 'aria-label': 'Find requests', spellcheck: 'false', id: 'hx-find', onInput: (event: Event) => {
    const value = (event.target as HTMLInputElement).value
    httpUi.set({ filter: value }, 'side')
    requestAnimationFrame(() => { const input = document.getElementById('hx-find') as HTMLInputElement | null; input?.focus(); input?.setSelectionRange(value.length, value.length) })
  } })
  return [
    h('div', { class: 'hx-side-head' }, h('b', {}, 'Collections'), hxIconButton('New collection', HX.plus, () => void newCollection()), hxGhost('Import', (event) => openImportMenu(event.currentTarget as Element))),
    h('div', { class: 'hx-search' }, icon(HX.search), search),
    h('div', { class: 'hx-tree', role: 'tree', 'aria-label': 'Collections' }, ...rows.map((row) => treeNode(row, tabs.activeId)), rows.length === 0 ? h('p', { class: 'hx-hint' }, filter ? 'No request matches.' : 'No collections yet. Create one, import one, or paste a curl.') : null),
    projectFoot()
  ]
}

function projectFoot(): HTMLElement {
  const { projectDir } = httpUi.state
  const button = h('button', { class: 'hx-ghost small', type: 'button', id: 'hx-project', 'aria-haspopup': 'menu', 'aria-label': `Project: ${projectName(projectDir)}`, onClick: () => openMenu(button, projectChoices().map((choice): MenuEntry => ({ label: choice.name, tick: choice.folder === projectDir, hint: choice.folder === null ? 'app data' : undefined, onSelect: () => switchProject(choice.folder) })), 240) }, projectName(projectDir), icon(HX.chev))
  return h('div', { class: 'hx-side-foot' }, button, h('span', {}, projectDir === null ? 'personal · this machine' : '.dawsha/http · in git'))
}

const shownResponses = new Set<string>()

function historyRow(entry: HistoryEntry): HTMLElement {
  const tone = statusTone(entry.status)
  const shown = shownResponses.has(entry.id)
  if (shown) loadStoredResponse(entry.id, () => httpUi.set({}, 'side'))
  const toggle = (event: Event): void => {
    event.stopPropagation()
    if (shown) shownResponses.delete(entry.id)
    else shownResponses.add(entry.id)
    httpUi.set({}, 'side')
  }
  const view = entry.status === null ? null : h('span', { class: 'hx-hist-view', role: 'button', tabindex: '0', 'data-hist-response': entry.id, 'aria-expanded': String(shown), onClick: toggle, onKeydown: (event: Event) => { const key = (event as KeyboardEvent).key; if (key === 'Enter' || key === ' ') { event.preventDefault(); toggle(event) } } }, shown ? 'Hide response' : 'Show response')
  const row = h(
    'button',
    { class: 'hx-hist', type: 'button', onClick: () => openDraft(requestFromHistory(entry)) },
    h('span', { class: `hx-mt ${methodClass(entry.method)}` }, methodShort(entry.method)),
    h('span', { class: 'hx-nm', dir: 'auto' }, pathOf(entry.url)),
    h('span', { class: `hx-status ${tone}` }, entry.status === null ? 'err' : String(entry.status)),
    h('small', {}, `${clockTime(entry.at)} · ${formatMs(entry.totalMs)} · ${callerName(entry.caller)} · `, view)
  )
  return shown ? h('div', { class: 'hx-hist-wrap' }, row, h('div', { class: 'hx-hist-body' }, storedResponseView(cachedResponse(entry.id)))) : row
}

function historyPane(): HTMLElement[] {
  const { history, filter } = httpUi.state
  const query = filter.trim().toLowerCase()
  const shown = history.filter((entry) => query === '' || entry.url.toLowerCase().includes(query) || String(entry.status ?? '').includes(query))
  const days = new Map<string, HistoryEntry[]>()
  for (const entry of shown) days.set(dayLabel(entry.at), [...(days.get(dayLabel(entry.at)) ?? []), entry])
  const search = h('input', { type: 'text', value: filter, placeholder: 'Filter by URL or status', 'aria-label': 'Filter history', spellcheck: 'false', id: 'hx-find', onInput: (event: Event) => {
    const value = (event.target as HTMLInputElement).value
    httpUi.set({ filter: value }, 'side')
    requestAnimationFrame(() => { const input = document.getElementById('hx-find') as HTMLInputElement | null; input?.focus(); input?.setSelectionRange(value.length, value.length) })
  } })
  return [
    h('div', { class: 'hx-side-head' }, h('b', {}, 'History')),
    h('div', { class: 'hx-search' }, icon(HX.search), search),
    h('div', { class: 'hx-tree' }, ...[...days].flatMap(([day, entries]) => [h('div', { class: 'hx-day' }, day), ...entries.map(historyRow)]), shown.length === 0 ? h('p', { class: 'hx-hint' }, 'Nothing sent yet.') : null)
  ]
}

export function sidebar(): HTMLElement {
  return region('aside', 'hx-side', ['side', 'tabs'], (el) => {
    const keep = document.activeElement?.id === 'hx-find'
    el.replaceChildren(...(httpUi.state.side === 'history' ? historyPane() : collectionsPane()))
    if (keep) { const input = document.getElementById('hx-find') as HTMLInputElement | null; input?.focus(); input?.setSelectionRange(input.value.length, input.value.length) }
  })
}


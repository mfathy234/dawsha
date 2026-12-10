import { h, icon } from '../dom'
import { methodClass, methodShort } from './format'
import { HX } from './httpIcons'
import { deleteItem, duplicateRequest, moveItem, newCollection, newFolder, openDraft, openSaved, projectChoices, projectName, renameItem, switchProject } from './httpWorkspace'
import { httpUi, currentTab } from './httpState'
import { openImportMenu, exportCollectionTo } from './importMenu'
import { openMenu, type MenuEntry } from './menus'
import { region } from './region'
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
    h('div', { class: 'hx-tree', role: 'tree', 'aria-label': 'Collections' }, ...rows.map((row) => treeNode(row, tabs.activeId)), rows.length === 0 ? (filter ? h('p', { class: 'hx-hint' }, 'No request matches.') : emptyTree()) : null),
    projectFoot()
  ]
}

function projectFoot(): HTMLElement {
  const { projectDir } = httpUi.state
  const button = h('button', { class: 'hx-ghost small', type: 'button', id: 'hx-project', 'aria-haspopup': 'menu', 'aria-label': `Project: ${projectName(projectDir)}`, onClick: () => openMenu(button, projectChoices().map((choice): MenuEntry => ({ label: choice.name, tick: choice.folder === projectDir, hint: choice.folder === null ? 'app data' : undefined, onSelect: () => switchProject(choice.folder) })), 240) }, projectName(projectDir), icon(HX.chev))
  return h('div', { class: 'hx-side-foot' }, button, h('span', {}, projectDir === null ? 'personal · this machine' : '.dawsha/http · in git'))
}

export function sidebar(): HTMLElement {
  return region('aside', 'hx-side', ['side', 'tabs'], (el) => {
    const keep = document.activeElement?.id === 'hx-find'
    el.replaceChildren(...(collectionsPane()))
    if (keep) { const input = document.getElementById('hx-find') as HTMLInputElement | null; input?.focus(); input?.setSelectionRange(input.value.length, input.value.length) }
  })
}


function emptyTree(): HTMLElement {
  const imports = h('button', { class: 'hx-btn small', type: 'button', onClick: () => openImportMenu(imports) }, 'Import…')
  return h('div', { class: 'hx-tree-empty' }, h('p', { class: 'hx-hint' }, 'No collections yet. Make one to keep requests together, or paste a curl into the URL bar.'), h('div', { class: 'hx-row', style: 'justify-content:flex-start;padding:0 10px' }, h('button', { class: 'hx-btn small', type: 'button', id: 'hx-empty-new-collection', onClick: () => void newCollection() }, icon(HX.plus), 'New collection'), imports))
}

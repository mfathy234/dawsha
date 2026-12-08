import type { FileTouch } from '../../shared/chatInventory'
import { buildTouchTree, touchCounts, type TouchFilter, type TouchNode } from '../../shared/inventoryTree'
import { h, icon } from '../dom'
import { fileIcon } from '../files/fileIcon'
import { ICONS } from '../icons'
import { empty, lead } from './inventoryRows'
import { INVENTORY_TEXT } from './inventoryText'

const INDENT_PX = 14
const BASE_INDENT_PX = 8
const FILTERS: readonly TouchFilter[] = ['all', 'changed', 'read']

export interface FilesState {
  filter: TouchFilter
  /** Folders the person closed; every folder starts open. */
  closed: ReadonlySet<string>
}

export interface FilesActions {
  setFilter(filter: TouchFilter): void
  toggleFolder(path: string): void
  open(touch: FileTouch): void
  /** What a click on the file does, for its label and tooltip; null when it does nothing. */
  openLabel(touch: FileTouch): string | null
  menu(touch: FileTouch, at: { x: number; y: number; anchor?: DOMRect }, returnFocus: HTMLElement): void
}

/** The session created or edited the file, or git saw it change while the session ran. */
export const fileChanged = (touch: FileTouch): boolean => touch.created || touch.edits > 0 || touch.seenByGit

/** The marks a file carries, never colour alone: C created, E edited, R read. */
function marks(touch: FileTouch): { letter: string; label: string }[] {
  const out: { letter: string; label: string }[] = []
  if (touch.created) out.push({ letter: 'C', label: INVENTORY_TEXT.marks.created })
  else if (touch.edits > 0) out.push({ letter: 'E', label: INVENTORY_TEXT.marks.edited })
  if (touch.reads > 0) out.push({ letter: 'R', label: INVENTORY_TEXT.marks.read })
  return out
}

/** The quiet words beside a name: who or what changed the file. */
function tags(touch: FileTouch): HTMLElement[] {
  const out: HTMLElement[] = []
  if (touch.byHelper) out.push(h('small', { class: 'inv-tag' }, INVENTORY_TEXT.helper))
  if (touch.seenByGit) out.push(h('small', { class: 'inv-tag', title: INVENTORY_TEXT.seenByGitLabel }, INVENTORY_TEXT.seenByGit))
  else if (touch.viaShell) out.push(h('small', { class: 'inv-tag', title: INVENTORY_TEXT.viaShellLabel }, INVENTORY_TEXT.viaShell))
  return out
}

function fileRow(node: TouchNode, depth: number, actions: FilesActions): HTMLElement {
  const touch = node.touch as FileTouch
  const found = marks(touch)
  const action = actions.openLabel(touch)
  const label = `${node.name}, ${found.map((mark) => mark.label).join(', ')}${touch.seenByGit ? `, ${INVENTORY_TEXT.seenByGitLabel}` : touch.viaShell ? `, ${INVENTORY_TEXT.viaShellLabel}` : ''}`
  const row = h(
    'div',
    {
      class: 'inv-row file',
      role: 'treeitem',
      tabindex: '-1',
      'aria-level': String(depth + 1),
      'aria-label': label,
      // What a click does, read after the name and shown in the tooltip.
      'aria-description': action ?? undefined,
      'data-inv-focus': `f:${node.path}`,
      'data-inv-item': `f:${node.path}`,
      'data-inv-sig': `${touch.reads}:${touch.edits}:${touch.added}:${touch.removed}:${touch.created}`,
      title: action ? `${touch.path}
${action}` : touch.path,
      style: `padding-inline-start:${depth * INDENT_PX + BASE_INDENT_PX}px`,
      onClick: () => actions.open(touch)
    },
    lead(fileIcon(node.name)),
    h('span', { class: 'inv-name', dir: 'auto' }, node.name, ...tags(touch)),
    h(
      'span',
      { class: 'inv-lines' },
      ...(touch.edits > 0 && (touch.added > 0 || touch.removed > 0) ? [h('b', { class: 'add' }, `+${touch.added}`), h('u', { class: 'del' }, `−${touch.removed}`)] : [])
    ),
    h('span', { class: `inv-mk${touch.created ? ' c' : touch.edits > 0 ? ' e' : ''}`, 'aria-hidden': 'true', title: found.map((mark) => mark.label).join(', ') }, found.map((mark) => mark.letter).join(''))
  )
  row.addEventListener('contextmenu', (event) => {
    event.preventDefault()
    actions.menu(touch, { x: event.clientX, y: event.clientY }, row)
  })
  return row
}

function folderRow(node: TouchNode, depth: number, open: boolean, actions: FilesActions): HTMLElement {
  return h(
    'div',
    {
      class: 'inv-row folder',
      role: 'treeitem',
      tabindex: '-1',
      'aria-level': String(depth + 1),
      'aria-expanded': String(open),
      'data-inv-focus': `d:${node.path}`,
      style: `padding-inline-start:${depth * INDENT_PX + BASE_INDENT_PX}px`,
      onClick: () => actions.toggleFolder(node.path)
    },
    lead(h('span', { class: `inv-twist${open ? ' open' : ''}`, 'aria-hidden': 'true' }, icon(ICONS.chevronRight))),
    h('span', { class: 'inv-name', dir: 'auto' }, node.name),
    h('span', { class: 'inv-folder-count' }, String(node.files)),
    h('span')
  )
}

/** Rows of the open part of the tree, each with the node it shows and its parent row. */
interface Visible {
  row: HTMLElement
  node: TouchNode
  parent: number
}

function rows(nodes: readonly TouchNode[], depth: number, parent: number, state: FilesState, actions: FilesActions, out: Visible[]): void {
  for (const node of nodes) {
    if (node.kind === 'file') {
      out.push({ row: fileRow(node, depth, actions), node, parent })
      continue
    }
    const open = !state.closed.has(node.path)
    const index = out.length
    out.push({ row: folderRow(node, depth, open, actions), node, parent })
    if (open) rows(node.children, depth + 1, index, state, actions, out)
  }
}

/** Arrow keys walk the open rows, Right and Left open and close folders, Enter opens, the menu key shows actions. */
function onTreeKey(event: KeyboardEvent, visible: readonly Visible[], state: FilesState, actions: FilesActions): void {
  const index = visible.findIndex((entry) => entry.row === document.activeElement)
  if (index < 0) return
  const { node, row, parent } = visible[index]
  const focus = (at: number): void => visible[Math.max(0, Math.min(visible.length - 1, at))]?.row.focus()
  const folderOpen = node.kind === 'folder' && !state.closed.has(node.path)
  switch (event.key) {
    case 'ArrowDown': focus(index + 1); break
    case 'ArrowUp': focus(index - 1); break
    case 'Home': focus(0); break
    case 'End': focus(visible.length - 1); break
    case 'ArrowRight':
      if (node.kind === 'folder' && !folderOpen) actions.toggleFolder(node.path)
      else if (folderOpen) focus(index + 1)
      break
    case 'ArrowLeft':
      if (folderOpen) actions.toggleFolder(node.path)
      else if (parent >= 0) focus(parent)
      break
    case 'Enter':
    case ' ':
      if (node.touch) actions.open(node.touch)
      else actions.toggleFolder(node.path)
      break
    case 'ContextMenu':
    case 'F10':
      if (event.key === 'F10' && !event.shiftKey) return
      if (!node.touch) return
      {
        const rect = row.getBoundingClientRect()
        actions.menu(node.touch, { x: rect.left, y: rect.bottom, anchor: rect }, row)
      }
      break
    default:
      return
  }
  event.preventDefault()
  event.stopPropagation()
}

function filterBar(files: readonly FileTouch[], state: FilesState, actions: FilesActions): HTMLElement {
  const counts = touchCounts(files)
  return h(
    'div',
    { class: 'inv-seg', role: 'group', 'aria-label': INVENTORY_TEXT.filtersLabel },
    ...FILTERS.map((filter) =>
      h(
        'button',
        { class: `inv-seg-btn${state.filter === filter ? ' selected' : ''}`, type: 'button', 'aria-pressed': String(state.filter === filter), 'data-inv-filter': filter, 'data-inv-focus': `filter:${filter}`, onClick: () => actions.setFilter(filter) },
        INVENTORY_TEXT.filters[filter],
        h('span', { class: 'inv-seg-count' }, String(counts[filter]))
      )
    )
  )
}

/** The files the session touched as a tree, with filter chips above it. */
export function filesBody(files: readonly FileTouch[], folder: string, home: string, state: FilesState, actions: FilesActions): Node[] {
  if (files.length === 0) return [empty(INVENTORY_TEXT.noFiles)]
  const visible: Visible[] = []
  rows(buildTouchTree(files, folder, state.filter, home), 0, -1, state, actions, visible)
  if (visible.length === 0) return [filterBar(files, state, actions), empty(INVENTORY_TEXT.noFiles)]
  visible[0].row.tabIndex = 0
  const tree = h('div', { class: 'inv-tree', role: 'tree', 'aria-label': INVENTORY_TEXT.sections.files }, ...visible.map((entry) => entry.row))
  tree.addEventListener('keydown', (event) => onTreeKey(event, visible, state, actions))
  // The row that has focus is the one Tab returns to.
  tree.addEventListener('focusin', (event) => {
    for (const entry of visible) entry.row.tabIndex = entry.row === event.target ? 0 : -1
  })
  return [filterBar(files, state, actions), tree]
}

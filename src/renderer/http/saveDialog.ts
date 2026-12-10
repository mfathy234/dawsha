import type { Collection } from '../../shared/http/types'
import { present, nextDialogId } from '../components/dialogs'
import { h } from '../dom'
import { dropdown } from './dropdown'

export interface SaveTarget {
  name: string
  collectionId: string
  parentId: string | null
  /** Set when the request goes into a collection that does not exist yet. */
  newCollection?: string
}

const NEW = 'new'

function targets(collections: readonly Collection[]): { label: string; collectionId: string; parentId: string | null }[] {
  const out: { label: string; collectionId: string; parentId: string | null }[] = []
  for (const collection of collections) {
    out.push({ label: collection.name, collectionId: collection.id, parentId: null })
    const walk = (ids: readonly string[], trail: string): void => {
      for (const id of ids) {
        const folder = collection.folders[id]
        if (!folder) continue
        out.push({ label: `${trail} / ${folder.name}`, collectionId: collection.id, parentId: id })
        walk(folder.order, `${trail} / ${folder.name}`)
      }
    }
    walk(collection.order, collection.name)
  }
  return out
}

export function openSaveDialog(initialName: string, collections: readonly Collection[]): Promise<SaveTarget | null> {
  const id = nextDialogId()
  const options = targets(collections)
  let chosen = options.length === 0 ? NEW : '0'
  const name = h('input', { class: 'text-input', id: `hx-save-name-${id}`, type: 'text', value: initialName, autocomplete: 'off', spellcheck: 'false', dir: 'auto' })
  const collectionName = h('input', { class: 'text-input', id: `hx-save-collection-${id}`, type: 'text', value: '', placeholder: 'Collection name', 'aria-label': 'New collection name', autocomplete: 'off', spellcheck: 'false', dir: 'auto' })
  const whereHost = h('div', { class: 'hx-save-where' })
  const collectionRow = h('div', { class: 'hx-save-new' }, h('label', { for: `hx-save-collection-${id}`, class: 'dialog-label' }, 'New collection'), collectionName)
  const cancel = h('button', { class: 'btn ghost', type: 'button' }, 'Cancel')
  const confirm = h('button', { class: 'btn primary', type: 'button', 'data-confirm': '' }, 'Save request')
  const drawWhere = (): void => {
    const choices = [...options.map((option, index) => ({ id: String(index), label: option.label })), { id: NEW, label: 'New collection…' }]
    whereHost.replaceChildren(dropdown('Save to', `hx-save-where-${id}`, choices, chosen, (value) => { chosen = value; drawWhere(); if (value === NEW) collectionName.focus() }, 320))
    collectionRow.hidden = chosen !== NEW
  }
  drawWhere()
  const dialog = h(
    'div',
    { class: 'dialog', role: 'dialog', 'aria-modal': 'true', 'aria-label': 'Save request' },
    h('h2', {}, 'Save request'),
    h('label', { for: `hx-save-name-${id}`, class: 'dialog-label' }, 'Request name'),
    name,
    h('label', { for: `hx-save-where-${id}`, class: 'dialog-label' }, 'Save to'),
    whereHost,
    collectionRow,
    h('div', { class: 'dialog-actions' }, cancel, confirm)
  )
  const shown = present<SaveTarget | null>(dialog, null, name)
  name.select()
  const submit = (): void => {
    if (name.value.trim() === '') return
    if (chosen === NEW) {
      if (collectionName.value.trim() === '') return void collectionName.focus()
      return shown.finish({ name: name.value.trim(), collectionId: '', parentId: null, newCollection: collectionName.value.trim() })
    }
    const target = options[Number(chosen)]
    if (!target) return
    shown.finish({ name: name.value.trim(), collectionId: target.collectionId, parentId: target.parentId })
  }
  for (const field of [name, collectionName]) field.addEventListener('keydown', (event) => {
    if (event.key !== 'Enter') return
    event.preventDefault()
    event.stopPropagation()
    submit()
  })
  cancel.addEventListener('click', () => shown.finish(null))
  confirm.addEventListener('click', submit)
  return shown.result
}

import type { Collection } from '../../shared/http/types'
import { present, nextDialogId } from '../components/dialogs'
import { h } from '../dom'

export interface SaveTarget {
  name: string
  collectionId: string
  parentId: string | null
}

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
  const name = h('input', { class: 'text-input', id: `hx-save-name-${id}`, type: 'text', value: initialName, autocomplete: 'off', spellcheck: 'false', dir: 'auto' })
  const where = h('select', { class: 'text-input', id: `hx-save-where-${id}`, 'aria-label': 'Save to' }, ...options.map((option, index) => h('option', { value: String(index) }, option.label)))
  const cancel = h('button', { class: 'btn ghost', type: 'button' }, 'Cancel')
  const confirm = h('button', { class: 'btn primary', type: 'button', 'data-confirm': '', disabled: options.length === 0 }, 'Save request')
  const empty = options.length === 0 ? h('p', { class: 'dialog-hint' }, 'Create a collection first, then save into it.') : null
  const dialog = h(
    'div',
    { class: 'dialog', role: 'dialog', 'aria-modal': 'true', 'aria-label': 'Save request' },
    h('h2', {}, 'Save request'),
    h('label', { for: `hx-save-name-${id}`, class: 'dialog-label' }, 'Request name'),
    name,
    h('label', { for: `hx-save-where-${id}`, class: 'dialog-label' }, 'Save to'),
    where,
    empty,
    h('div', { class: 'dialog-actions' }, cancel, confirm)
  )
  const shown = present<SaveTarget | null>(dialog, null, name)
  name.select()
  const submit = (): void => {
    const target = options[Number(where.value)]
    if (!target || name.value.trim() === '') return
    shown.finish({ name: name.value.trim(), collectionId: target.collectionId, parentId: target.parentId })
  }
  name.addEventListener('keydown', (event) => {
    if (event.key !== 'Enter') return
    event.preventDefault()
    event.stopPropagation()
    submit()
  })
  cancel.addEventListener('click', () => shown.finish(null))
  confirm.addEventListener('click', submit)
  return shown.result
}

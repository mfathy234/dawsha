import { api } from '../../api'
import { toast } from '../../components/toast'
import { h, icon } from '../../dom'
import { ICONS } from '../../icons'
import { allResolved, conflictCount, diff3Merge, mergedText, type MergeResult, type Resolution } from '../../../shared/diff3'
import type { FileDoc } from '../fileDoc'
import { mountOverTheStage } from './stageOverlay'
import './history.css'

const CHOICES: ReadonlyArray<{ id: Resolution; label: string }> = [
  { id: 'mine', label: 'Accept mine' },
  { id: 'theirs', label: 'Accept theirs' },
  { id: 'both', label: 'Accept both' },
  { id: 'base', label: 'Use base' }
]
const baseName = (path: string): string => path.split('/').pop() ?? path

const column = (title: string, sub: string, lines: readonly string[]): HTMLElement =>
  h('div', { class: 'files-merge-col' }, h('h3', {}, title, h('small', {}, sub)), h('pre', {}, lines.length > 0 ? lines.join('\n') : ' '))

/**
 * The three-way merge of a file changed on disk while it had unsaved edits: base is the last saved text,
 * mine the buffer, theirs the disk. Nothing is written until every conflict has a choice (or the result is edited and has no markers left).
 */
export async function openMergeView(doc: FileDoc): Promise<void> {
  const editor = doc.editor
  if (!editor) return
  const name = baseName(doc.path)
  const disk = await api.projectFile(doc.folder, doc.path).catch(() => null)
  if (!disk?.ok || disk.text === null) {
    toast(disk?.ok === false ? disk.error : `Could not read ${name} from disk.`)
    return
  }
  const mine = editor.getText()
  const theirs = disk.text
  const merge: MergeResult = diff3Merge(doc.savedText, mine, theirs)
  const total = conflictCount(merge.chunks)
  const choices: Array<Resolution | null> = Array.from({ length: total }, () => null)
  let manual: string | null = null

  const summary = h('small', { class: 'files-merge-count', id: 'files-merge-count' })
  const result = h('textarea', { class: 'files-merge-result', id: 'files-merge-result', spellcheck: false, readonly: true, 'aria-label': 'Merged result' }) as HTMLTextAreaElement
  const complete = h('button', { class: 'btn primary', type: 'button', id: 'files-merge-complete' }, icon(ICONS.check), 'Complete merge') as HTMLButtonElement
  const editButton = h('button', { class: 'btn', type: 'button', id: 'files-merge-edit' }, 'Edit by hand') as HTMLButtonElement
  const blocks = h('div', { class: 'files-merge-blocks' })
  const buttons: HTMLButtonElement[][] = []

  const current = (): string => manual ?? mergedText(merge, choices)
  const unresolved = (): boolean => (manual === null ? !allResolved(merge, choices) : /^(<<<<<<<|>>>>>>>) /m.test(result.value))
  const refresh = (): void => {
    if (manual === null) result.value = current()
    const done = choices.filter(Boolean).length
    summary.textContent = manual !== null ? 'Edited by hand' : total === 0 ? 'No conflicts' : `${done} of ${total} resolved`
    complete.disabled = unresolved()
    buttons.forEach((row, index) => row.forEach((button, at) => {
      const on = choices[index] === CHOICES[at].id
      button.setAttribute('aria-pressed', String(on))
      button.classList.toggle('on', on)
      button.disabled = manual !== null
    }))
  }

  let conflictIndex = 0
  for (const chunk of merge.chunks) {
    if (chunk.type !== 'conflict') continue
    const index = conflictIndex++
    const row: HTMLButtonElement[] = CHOICES.map((choice) => h('button', {
      class: 'btn small',
      type: 'button',
      'data-resolve': `${index}:${choice.id}`,
      'aria-pressed': 'false',
      onClick: () => { choices[index] = choice.id; refresh() }
    }, choice.label) as HTMLButtonElement)
    buttons.push(row)
    blocks.append(
      h('div', { class: 'files-merge-conflict', 'data-conflict': String(index) },
        h('div', { class: 'files-merge-cols' }, column('Base', 'your last save', chunk.base), column('Mine', 'the buffer, unsaved', chunk.mine), column('Theirs', 'on disk', chunk.theirs)),
        h('div', { class: 'files-merge-choose' }, h('b', {}, `Conflict ${index + 1} of ${total}`), ...row))
    )
  }
  if (total === 0) blocks.append(h('div', { class: 'files-merge-clean' }, 'Your edits and the changes on disk do not overlap, so they merge cleanly.'))

  const dialog = h('section', { class: 'files-merge', id: 'files-merge-view', role: 'region', 'aria-label': `Merge ${name}` },
    h('div', { class: 'files-merge-banner' },
      h('div', {}, h('h2', {}, `${name} changed on disk while you had unsaved edits`), h('p', {}, 'Choose what to keep for each conflict. Your unsaved text stays in the timeline either way.')),
      h('div', { class: 'files-merge-all' },
        h('button', { class: 'btn small', type: 'button', id: 'files-merge-all-mine', onClick: () => { choices.fill('mine'); manual = null; refresh() } }, 'Accept all mine'),
        h('button', { class: 'btn small', type: 'button', id: 'files-merge-all-theirs', onClick: () => { choices.fill('theirs'); manual = null; refresh() } }, 'Accept all theirs'))),
    h('div', { class: 'files-merge-middle' }, blocks, h('div', { class: 'files-merge-head' }, h('b', {}, 'Result'), summary), result),
    h('div', { class: 'files-merge-foot' }, complete, editButton, h('button', { class: 'btn ghost', type: 'button', id: 'files-merge-cancel', onClick: () => presented.finish(false) }, 'Cancel'),
      h('span', { class: 'files-merge-note' }, 'Saving stays blocked until every conflict is resolved.')))
  let unmount = (): void => undefined
  let settle: (value: boolean) => void = () => undefined
  const result_ = new Promise<boolean>((resolve) => { settle = resolve })
  const presented = { result: result_, finish: (value: boolean): void => { unmount(); settle(value) } }
  unmount = mountOverTheStage(dialog, () => presented.finish(false))
  ;(blocks.querySelector<HTMLElement>('button') ?? complete).focus()

  editButton.addEventListener('click', () => {
    const editing = result.readOnly
    result.readOnly = !editing
    editButton.textContent = editing ? 'Back to choices' : 'Edit by hand'
    if (editing) {
      manual = result.value
      result.focus()
    } else {
      manual = null
    }
    refresh()
  })
  result.addEventListener('input', () => {
    manual = result.value
    refresh()
  })
  complete.addEventListener('click', async () => {
    if (unresolved()) return
    const text = manual ?? current()
    presented.finish(true)
    await api.localHistory.snapshot({ folder: doc.folder, path: doc.path, text: mine, source: 'buffer' }).catch(() => undefined)
    await api.localHistory.snapshot({ folder: doc.folder, path: doc.path, text: theirs, source: 'disk' }).catch(() => undefined)
    editor.setText(text)
    const outcome = await doc.overwrite()
    if (outcome === 'failed') toast(`Could not save the merged ${name}.`)
  })
  refresh()
  await presented.result
}

import type { FormField, KeyValue } from '../../shared/http/types'
import { h, icon } from '../dom'
import { http } from './httpClient'
import { HX } from './httpIcons'
import { emptyRow } from './requestModel'
import { hxCheck } from './ui'

export interface KvOptions {
  columns?: readonly ('key' | 'value' | 'description' | 'type')[]
  headings?: Partial<Record<'key' | 'value' | 'description' | 'type', string>>
  lockKeys?: boolean
  placeholders?: { key?: string; value?: string }
  label: string
}

type Row = KeyValue | FormField

const HEADINGS = { key: 'Key', value: 'Value', description: 'Description', type: 'Type' }

export function kvTable(initial: readonly Row[], onChange: (rows: Row[]) => void, options: KvOptions): HTMLElement {
  const columns = options.columns ?? ['key', 'value', 'description']
  const typed = columns.includes('type')
  let rows: Row[] = [...initial]
  const body = h('tbody')
  let focusAt: { row: number; col: string } | null = null

  const commit = (next: Row[]): void => {
    rows = next
    onChange(rows)
  }
  const patch = (index: number, change: Partial<FormField>): void => commit(rows.map((row, at) => (at === index ? { ...row, ...change } : row)))

  const input = (index: number, column: 'key' | 'value' | 'description', blank: boolean): HTMLElement => {
    const row = rows[index] ?? emptyRow()
    const cell = h('input', {
      class: 'hx-cell', type: 'text', spellcheck: 'false', autocomplete: 'off', dir: 'auto', value: row[column] ?? '', 'data-col': column, 'data-row': String(index), 'aria-label': `${options.label} ${HEADINGS[column].toLowerCase()}${blank ? ' (new row)' : ''}`,
      placeholder: blank ? (column === 'key' ? (options.placeholders?.key ?? 'Key') : column === 'value' ? (options.placeholders?.value ?? 'Value') : '') : '',
      readonly: options.lockKeys && column === 'key' && !blank
    })
    cell.addEventListener('input', () => {
      const text = cell.value
      if (blank) {
        if (text === '') return
        focusAt = { row: index, col: column }
        commit([...rows, { ...emptyRow(), ...(typed ? { type: 'text' as const } : {}), [column]: text }])
        draw()
      } else patch(index, { [column]: text })
    })
    return cell
  }

  const fileButton = (index: number, row: Row): HTMLElement =>
    h('button', { class: 'hx-btn small', type: 'button', onClick: () => void http().pickFile('body').then((file) => { if (file) { patch(index, { value: file }); draw() } }) }, (row as FormField).value === '' ? 'Choose file…' : (row.value.split(/[\\/]/).pop() ?? row.value))

  const valueCell = (index: number, row: Row, blank: boolean): HTMLElement => (typed && !blank && (row as FormField).type === 'file' ? fileButton(index, row) : input(index, 'value', blank))

  const line = (index: number, blank: boolean): HTMLElement => {
    const row = rows[index] ?? emptyRow()
    const cells: Node[] = [
      h('td', { class: 'c' }, blank ? null : hxCheck(row.enabled, `Enable ${row.key || 'row'}`, (value) => { patch(index, { enabled: value }); draw() }))
    ]
    for (const column of columns) {
      if (column === 'type') {
        cells.push(h('td', { class: 't' }, blank ? null : h('select', { class: 'hx-cell', 'aria-label': `${row.key || 'Row'} type`, onChange: (event: Event) => { patch(index, { type: (event.target as HTMLSelectElement).value as 'text' | 'file', value: '' }); draw() } }, h('option', { value: 'text', selected: (row as FormField).type !== 'file' }, 'Text'), h('option', { value: 'file', selected: (row as FormField).type === 'file' }, 'File'))))
      } else cells.push(h('td', {}, column === 'value' ? valueCell(index, row, blank) : input(index, column, blank)))
    }
    cells.push(h('td', { class: 'x' }, blank || options.lockKeys ? null : h('button', { class: 'hx-del', type: 'button', 'aria-label': `Delete ${row.key || 'row'}`, onClick: () => { commit(rows.filter((_, at) => at !== index)); draw() } }, icon(HX.x))))
    return h('tr', { class: blank ? 'add' : row.enabled ? '' : 'off' }, ...cells)
  }

  const draw = (): void => {
    body.replaceChildren(...rows.map((_, index) => line(index, false)), ...(options.lockKeys ? [] : [line(rows.length, true)]))
    if (focusAt) {
      body.querySelector<HTMLInputElement>(`[data-row="${focusAt.row}"][data-col="${focusAt.col}"]`)?.focus()
      const target = body.querySelector<HTMLInputElement>(`[data-row="${focusAt.row}"][data-col="${focusAt.col}"]`)
      target?.setSelectionRange(target.value.length, target.value.length)
      focusAt = null
    }
  }
  draw()
  const head = h('tr', {}, h('th', { class: 'c' }), ...columns.map((column) => h('th', { class: column === 'type' ? 't' : '' }, options.headings?.[column] ?? HEADINGS[column])), h('th', { class: 'x' }))
  return h('table', { class: 'hx-kv', 'aria-label': options.label }, h('thead', {}, head), body)
}

export function readOnlyTable(rows: readonly [string, string, string][], headings: readonly [string, string, string]): HTMLElement {
  return h(
    'table',
    { class: 'hx-kv', 'aria-label': 'Added by Dawsha' },
    h('thead', {}, h('tr', {}, h('th', { class: 'c' }), ...headings.map((text) => h('th', {}, text)), h('th', { class: 'x' }))),
    h('tbody', {}, ...rows.map(([key, value, source]) => h('tr', {}, h('td', { class: 'c' }), h('td', { class: 'ro' }, key), h('td', { class: 'ro' }, value), h('td', { class: 'ro hx-muted', style: 'font-family:var(--font-ui)' }, source), h('td', { class: 'x' }))))
  )
}

import type { BoardScope, ProjectDelivery, WorkItem } from '../../shared/devops'
import { h } from '../dom'
import { devops, unwrap } from '../devops/client'
import { selectMenu } from './selectMenu'

/** A row of plain toggle buttons; the pressed one is filled, the rest are text. */
export function segmented<T extends string>(label: string, options: readonly (readonly [T, string])[], value: T, pick: (value: T) => void): HTMLElement {
  return h('div', { class: 'wb-seg', role: 'group', 'aria-label': label }, ...options.map(([id, text]) => h('button', {
    type: 'button', class: `wb-seg-option${id === value ? ' on' : ''}`, 'aria-pressed': String(id === value), onClick: () => pick(id)
  }, text)))
}

/** Dawsha's own dropdown over a native select; `fixed` options come first, then the names, then the current value if it vanished from the list. */
export function picker(label: string, fixed: readonly (readonly [string, string])[], names: readonly string[], value: string, pick: (value: string) => void): HTMLElement {
  const all: (readonly [string, string])[] = [...fixed, ...names.map(name => [name, name] as const)]
  if (value && !all.some(([id]) => id === value)) all.push([value, value])
  const select = h('select', { 'aria-label': label, onChange: () => pick(select.value) },
    ...all.map(([id, text]) => h('option', { value: id, selected: id === value }, text))) as HTMLSelectElement
  return selectMenu(select)
}

/** Splits a plain-text description into paragraphs, each with its own direction so Arabic and English both read right. */
export function paragraphs(text: string, limit = 2400): HTMLElement[] {
  const clipped = text.length > limit ? `${text.slice(0, limit)}…` : text
  return clipped.split(/\n{2,}/).map(part => part.trim()).filter(Boolean).map(part => h('p', { dir: 'auto' }, part))
}

export type ItemSet = { loading: boolean; items: { project: ProjectDelivery; item: WorkItem }[]; notices: string[] }

/** Reads everyone's stories and tasks from each project at once; a project that fails becomes a notice. */
export async function loadBoardItems(projects: readonly ProjectDelivery[], scope: BoardScope): Promise<Omit<ItemSet, 'loading'>> {
  const results = await Promise.allSettled(projects.map(project => unwrap(devops().boardItems(project.id, scope))))
  return {
    items: results.flatMap((result, index) => result.status === 'fulfilled' ? result.value.map(item => ({ project: projects[index], item })) : []),
    notices: results.flatMap((result, index) => result.status === 'rejected' ? [`${projects[index].name}: ${(result.reason as Error).message}`] : [])
  }
}

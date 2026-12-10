import { h, icon } from '../dom'
import { HX } from './httpIcons'
import { openMenu } from './menus'

export interface DropdownOption<T extends string> {
  id: T
  label: string
}

/** The shared dropdown: a trigger that opens the app's own menu, in place of a native select. */
export function dropdown<T extends string>(label: string, id: string, options: readonly DropdownOption<T>[], value: T, onPick: (value: T) => void, width = 200): HTMLButtonElement {
  const current = options.find((option) => option.id === value) ?? options[0]
  const trigger = h(
    'button',
    { class: 'hx-drop', type: 'button', id: id || undefined, 'aria-label': `${label}: ${current?.label ?? ''}`, 'aria-haspopup': 'menu', 'aria-expanded': 'false', onClick: () => openMenu(trigger, options.map((option) => ({ label: option.label, tick: option.id === value, onSelect: () => onPick(option.id) })), width) },
    h('span', { class: 'hx-drop-label' }, current?.label ?? ''),
    icon(HX.chev)
  ) as HTMLButtonElement
  return trigger
}

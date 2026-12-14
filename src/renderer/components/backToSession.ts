import { h, icon } from '../dom'
import { ICONS } from '../icons'

export function backToSessionButton(label: string, onClick: () => void, id: string): HTMLButtonElement {
  const button = h('button', { class: `btn small back-to-session${id === 'files-return' ? ' files-return' : ''}`, type: 'button', id, title: `Back to the ${label} session`, onClick })
  button.append(icon(ICONS.chevronLeft), h('span', { dir: 'auto' }, `Back to ${label}`))
  return button
}

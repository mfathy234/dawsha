import { h } from '../dom'

export const hxBtnPlain = (label: string, onClick: () => void): HTMLButtonElement => h('button', { class: 'hx-btn', type: 'button', onClick }, label)

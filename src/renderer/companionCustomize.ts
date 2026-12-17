import { COMPANION_ACCESSORIES, COMPANION_PALETTES, COMPANION_PIXELS, PALETTE_COLOURS, type CompanionSettings } from '../shared/companion'
import { effectivePalette } from '../shared/pip'
import { artFor, renderAccessory, renderPuppy } from './companionArt'
import { setCompanion, ACCESSORY_LABELS, PALETTE_LABELS } from './components/companion'
import { nextDialogId, present } from './components/dialogs'
import { h } from './dom'
import { store } from './state'

type Toggle = 'walks' | 'recap' | 'celebrates' | 'nudges' | 'sound' | 'reacts' | 'matchAccent' | 'quietHours'
const TOGGLES: readonly { key: Toggle; label: string }[] = [
  { key: 'walks', label: 'Walks to what needs you' }, { key: 'recap', label: 'Away recap' }, { key: 'celebrates', label: 'Celebrates merges and finished missions' },
  { key: 'nudges', label: 'Gentle nudges' }, { key: 'sound', label: 'Sounds' }, { key: 'reacts', label: 'Reacts to sessions' }
]

export const paletteVars = (settings: CompanionSettings, accent: string | undefined): Record<string, string> => {
  const [body, shade, accentColour, ink, cheek] = PALETTE_COLOURS[effectivePalette(settings, accent)]
  return { '--pet-body': body, '--pet-shade': shade, '--pet-accent': accentColour, '--pet-ink': ink, '--pet-cheek': cheek, '--pet-acc': '#fbbf24' }
}

/** Customize Pip: coat, accessory, behaviour, quiet hours and size, all applied as you pick. */
export async function openCustomizePip(): Promise<void> {
  if (document.getElementById('companion-customize')) return
  const id = nextDialogId()
  const close = h('button', { class: 'btn primary', type: 'button', id: 'companion-customize-done' }, 'Done')
  const stage = h('div', { class: 'pip-stage pip-live' })
  const body = h('div', { class: 'pip-options' })
  const dialog = h('div', { class: 'dialog pip-customize', id: 'companion-customize', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': `dlg-title-${id}` },
    h('h2', { id: `dlg-title-${id}` }, 'Customize Pip'), h('div', { class: 'pip-customize-grid' }, stage, body), h('div', { class: 'dialog-actions' }, close))
  const shown = present<void>(dialog, undefined, close)
  close.addEventListener('click', () => shown.finish())

  const chips = <T extends string>(name: string, labels: Readonly<Record<T, string>>, current: T, pick: (value: T) => void): HTMLElement =>
    h('div', { class: 'seg', role: 'group', 'aria-label': name, id: `pip-${name}` }, ...(Object.keys(labels) as T[]).map((value) => h('button', { type: 'button', class: current === value ? 'on' : '', 'data-value': value, 'aria-pressed': String(current === value), onClick: () => pick(value) }, labels[value])))
  const render = (): void => {
    const pet = store.state.settings.companion
    const accent = document.documentElement.dataset.accent
    const vars = paletteVars(pet, accent)
    for (const [name, value] of Object.entries(vars)) stage.style.setProperty(name, value)
    stage.style.setProperty('--pet-size', `${COMPANION_PIXELS.large}px`)
    stage.innerHTML = `<span class="pip-stage-art">${renderPuppy(artFor({ mood: 'idle', yawning: false, happy: true, confused: false, barking: false, waving: null }))}</span><span class="pip-stage-acc">${renderAccessory(pet.accessory)}</span>`
    const wearing = effectivePalette(pet, accent)
    const swatches = h('div', { class: 'pip-swatches', role: 'group', 'aria-label': 'Coat', id: 'pip-coat' }, ...COMPANION_PALETTES.map((palette) => h('button', {
      type: 'button', class: `pip-swatch${wearing === palette ? ' on' : ''}`, title: PALETTE_LABELS[palette], 'aria-label': PALETTE_LABELS[palette], 'aria-pressed': String(wearing === palette), 'data-value': palette,
      style: `background:${PALETTE_COLOURS[palette][0]}`, onClick: () => { setCompanion({ palette, matchAccent: false }); render() }
    })))
    const toggle = (key: Toggle, label: string): HTMLElement => h('label', { class: 'pip-toggle' }, h('input', { type: 'checkbox', id: `pip-opt-${key}`, checked: pet[key], onChange: (event: Event) => { setCompanion({ [key]: (event.target as HTMLInputElement).checked }); render() } }), label)
    const time = (key: 'quietFrom' | 'quietTo', label: string): HTMLElement => h('label', { class: 'pip-time' }, label, h('input', { type: 'time', id: `pip-${key}`, value: pet[key], disabled: !pet.quietHours, onChange: (event: Event) => { const value = (event.target as HTMLInputElement).value; if (value) setCompanion({ [key]: value }); render() } }))
    body.replaceChildren(
      h('b', {}, 'Coat'), swatches, toggle('matchAccent', 'Match accent'),
      h('b', {}, 'Accessory'), chips('accessory', ACCESSORY_LABELS, pet.accessory, (accessory) => { setCompanion({ accessory }); render() }),
      h('b', {}, 'Behaviour'), h('div', { class: 'pip-toggles' }, ...TOGGLES.map((t) => toggle(t.key, t.label))),
      h('b', {}, 'Quiet hours'), h('div', { class: 'pip-quiet' }, toggle('quietHours', 'Pip naps and stays silent'), time('quietFrom', 'From'), time('quietTo', 'To')),
      h('b', {}, 'Size'), chips('size', { small: 'Small', medium: 'Medium', large: 'Large' } as const, pet.size, (size) => { setCompanion({ size }); render() })
    )
  }
  render()
  await shown.result
}

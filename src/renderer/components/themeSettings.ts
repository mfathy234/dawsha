import { ACCENTS, inkOn, resolveAccent } from '../../shared/accents'
import { THEMES, findTheme, type Theme } from '../../shared/themes'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { pickTheme, resetThemeAndAccent, setAccent } from '../appearanceActions'
import type { AppState } from '../state'
import './themeSettings.css'

const mini = (theme: Theme): HTMLElement => {
  const { app } = theme
  const bar = (width: string, color: string, height = 5): HTMLElement => h('i', { style: `width:${width};height:${height}px;background:${color}` })
  return h('span', { class: 'theme-mini', style: `background:${app.background}` },
    h('span', { class: 'theme-mini-side', style: `background:${app.sidebar}` }, bar('70%', app.muted), bar('70%', app.accent), bar('55%', app.muted)),
    h('span', { class: 'theme-mini-pane', style: `background:${app.surface}` }, bar('56%', app.muted), bar('90%', app.border), bar('66%', app.muted), bar('45%', app.accent, 12)))
}

/** The Theme grid and Accent swatches of Settings > Appearance. */
export function themeSettings(state: AppState): HTMLElement[] {
  const { id, accent } = state.settings.theme
  const current = findTheme(id)
  const cards = THEMES.map((theme) => h('button', {
    class: `theme-card${theme.id === current.id ? ' selected' : ''}`, type: 'button', role: 'radio', id: `settings-theme-${theme.id}`,
    'aria-checked': String(theme.id === current.id), onClick: () => pickTheme(theme.id)
  }, mini(theme), h('span', { class: 'theme-card-name' }, theme.name)))
  const swatches = ACCENTS.map((swatch) => {
    const color = resolveAccent(current, swatch.id)!.accent
    const on = swatch.id === accent
    return h('button', {
      class: `accent-swatch${on ? ' selected' : ''}`, type: 'button', role: 'radio', id: `settings-accent-${swatch.id}`, title: swatch.name, 'aria-label': swatch.name,
      'aria-checked': String(on), style: `background:${color};color:${inkOn(color)}`, onClick: () => setAccent(on ? '' : swatch.id)
    }, on ? icon(ICONS.check) : null)
  })
  const chosen = ACCENTS.find((swatch) => swatch.id === accent)
  return [
    h('div', { class: 'set-block set-theme', id: 'settings-theme' },
      h('div', { class: 'set-theme-head' },
        h('h3', { class: 'set-subhead' }, 'Theme'),
        h('button', { class: 'btn ghost small', type: 'button', id: 'settings-theme-reset', disabled: id === 'grid-dark' && accent === '', onClick: () => resetThemeAndAccent() }, 'Reset')),
      h('div', { class: 'theme-grid', role: 'radiogroup', 'aria-label': 'Theme' }, ...cards)),
    h('div', { class: 'set-block set-accent', id: 'settings-accent' },
      h('h3', { class: 'set-subhead' }, 'Accent color'),
      h('div', { class: 'accent-row', role: 'radiogroup', 'aria-label': 'Accent color' }, ...swatches, h('span', { class: 'accent-name', id: 'settings-accent-name' }, chosen ? chosen.name : 'Theme default')),
      h('p', { class: 'hint' }, 'The accent colors buttons, focus rings, the terminal cursor and selection. It stays readable in light and dark themes.'))
  ]
}

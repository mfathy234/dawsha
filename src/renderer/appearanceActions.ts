import { DEFAULT_THEME_ID } from '../shared/themes'
import { applyTheme } from './themeManager'
import { DEFAULT_APPEARANCE, DESKTOP_APP_STYLE, type AppearanceSettings } from '../shared/appearance'
import type { SessionsLayout } from '../shared/board'
import { api } from './api'
import { toast } from './components/toast'
import { store } from './state'

/** Changes one or more appearance options. Panes and frame follow the class on the app root; the tone repaints the theme at once (the app shell notices the tone). */
export function setAppearance(patch: Partial<AppearanceSettings>): void {
  const appearance: AppearanceSettings = { ...store.state.settings.appearance, ...patch }
  store.set((state) => ({ ...state, settings: { ...state.settings, appearance } }))
  api.updateSettings({ appearance }).catch((error: unknown) => toast((error as Error).message || 'Could not save settings.'))
}

export const useDesktopAppStyle = (): void => setAppearance({ panes: DESKTOP_APP_STYLE.panes, frame: DESKTOP_APP_STYLE.frame, tone: DESKTOP_APP_STYLE.tone })

export const backToClassic = (): void => setAppearance({ panes: DEFAULT_APPEARANCE.panes, frame: DEFAULT_APPEARANCE.frame, tone: DEFAULT_APPEARANCE.tone })

/** The layout Dawsha opens in. Unlike the View menu it does not switch pages. */
export function setOpeningLayout(sessionsLayout: SessionsLayout): void {
  store.set((state) => ({ ...state, settings: { ...state.settings, sessionsLayout } }))
  api.updateSettings({ sessionsLayout }).catch((error: unknown) => toast((error as Error).message || 'Could not save settings.'))
}

function saveTheme(patch: { id?: string; accent?: string }): void {
  const theme = { ...store.state.settings.theme, ...patch }
  store.set((state) => ({ ...state, settings: { ...state.settings, theme } }))
  applyTheme(theme)
  api.updateSettings({ theme }).catch((error: unknown) => toast((error as Error).message || 'Could not save settings.'))
}

/** An accent swatch id, or an empty one for the theme's own accent. */
export const setAccent = (accent: string): void => saveTheme({ accent })

export const pickTheme = (id: string): void => saveTheme({ id })

export const resetThemeAndAccent = (): void => saveTheme({ id: DEFAULT_THEME_ID, accent: '' })

import { describe, expect, it } from 'vitest'
import { ACCENTS, applyAccent, resolveAccent, resolveAccentId } from '../../src/shared/accents'
import { contrastRatio } from '../../src/shared/contrast'
import { migrateSettings } from '../../src/shared/settingsSchema'
import { THEMES } from '../../src/shared/themes'

const MIN = 4.5

describe('accent ids', () => {
  it('keeps a known swatch and drops anything else', () => {
    expect(resolveAccentId('violet')).toBe('violet')
    expect(resolveAccentId('hotpink')).toBe('')
    expect(resolveAccentId(7)).toBe('')
    expect(resolveAccentId(undefined)).toBe('')
  })

  it('is saved and reloaded with the theme setting', () => {
    expect(migrateSettings({ theme: { id: 'midnight', accent: 'rose' } }).theme).toMatchObject({ id: 'midnight', accent: 'rose' })
    expect(migrateSettings({ theme: { id: 'midnight', accent: 'nope' } }).theme.accent).toBe('')
  })
})

describe.each(THEMES)('accents on $name', (theme) => {
  it('leaves the theme alone when no accent is chosen', () => {
    expect(applyAccent(theme, '')).toBe(theme)
  })

  it.each(ACCENTS)('$name drives the accent tokens and passes contrast', ({ id }) => {
    const tinted = applyAccent(theme, id)
    const { app, term } = tinted
    expect(app.accent).not.toBe(theme.app.accent === app.accent ? '' : theme.app.accent)
    for (const surface of [app.background, app.sidebar, app.surface, app.raised, app.overlay, app.well]) {
      expect(contrastRatio(app.accent, surface)).toBeGreaterThanOrEqual(MIN)
    }
    expect(contrastRatio(app.onAccent, app.accent)).toBeGreaterThanOrEqual(MIN)
    expect(contrastRatio(term.cursor, term.background)).toBeGreaterThanOrEqual(MIN)
    expect(contrastRatio(term.foreground, term.selectionBackground)).toBeGreaterThanOrEqual(MIN)
  })

  it('keeps everything that is not an accent', () => {
    const tinted = applyAccent(theme, 'sky')
    expect({ ...tinted.app, accent: '', onAccent: '' }).toEqual({ ...theme.app, accent: '', onAccent: '' })
    expect(tinted.term.foreground).toBe(theme.term.foreground)
    expect(tinted.term.background).toBe(theme.term.background)
  })
})

describe('accent colours', () => {
  it('uses the lighter swatch on dark themes and the darker one on light themes', () => {
    const dark = THEMES.find((theme) => theme.id === 'grid-dark')!
    const light = THEMES.find((theme) => theme.id === 'paper')!
    expect(resolveAccent(dark, 'sky')!.accent.toLowerCase()).toBe('#74b6ff')
    expect(resolveAccent(light, 'sky')!.accent.toLowerCase()).toBe('#1266ac')
  })

  it('returns null for an unknown id', () => {
    expect(resolveAccent(THEMES[0], 'nope')).toBeNull()
  })
})

describe.each(THEMES)('Ember on $name', (theme) => {
  it('paints the Ember colours with a label that reads on them', () => {
    const { app } = applyAccent(theme, 'ember')
    expect(app.accent).toBe(theme.kind === 'dark' ? '#e2713a' : '#d9622b')
    expect(contrastRatio(app.onAccent, app.accent)).toBeGreaterThanOrEqual(MIN)
  })
})

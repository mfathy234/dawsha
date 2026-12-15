import { EDITOR_COLORS, SYNTAX_COLORS, type SyntaxKind } from '../../../shared/syntaxPalette'
import type { EditorTheme } from '../editorApi'
import { resolveColor, toHex, withAlpha } from './cssColor'
import type { Monaco } from './runtime'

export const themeName = (theme: EditorTheme): string => (theme === 'dark' ? 'dawsha-dark' : 'dawsha-light')

const strip = (hex: string): string => hex.replace('#', '')

function tokenRules(kind: SyntaxKind): Array<{ token: string; foreground?: string; fontStyle?: string }> {
  const c = SYNTAX_COLORS[kind]
  return [
    { token: '', foreground: strip(EDITOR_COLORS[kind].foreground) },
    { token: 'keyword', foreground: strip(c.keyword) },
    { token: 'keyword.control', foreground: strip(c.control) },
    { token: 'keyword.flow', foreground: strip(c.control) },
    { token: 'keyword.json', foreground: strip(c.keyword) },
    { token: 'storage', foreground: strip(c.keyword) },
    { token: 'string', foreground: strip(c.string) },
    { token: 'string.escape', foreground: strip(c.escape) },
    { token: 'number', foreground: strip(c.number) },
    { token: 'number.float', foreground: strip(c.number) },
    { token: 'number.hex', foreground: strip(c.number) },
    { token: 'comment', foreground: strip(c.comment), fontStyle: 'italic' },
    { token: 'comment.doc', foreground: strip(c.comment), fontStyle: 'italic' },
    { token: 'type', foreground: strip(c.type) },
    { token: 'type.identifier', foreground: strip(c.type) },
    { token: 'identifier', foreground: strip(c.variable) },
    { token: 'variable', foreground: strip(c.variable) },
    { token: 'variable.predefined', foreground: strip(c.constant) },
    { token: 'predefined', foreground: strip(c.function) },
    { token: 'function', foreground: strip(c.function) },
    { token: 'constant', foreground: strip(c.constant) },
    { token: 'regexp', foreground: strip(c.regexp) },
    { token: 'tag', foreground: strip(c.tag) },
    { token: 'metatag', foreground: strip(c.tag) },
    { token: 'attribute.name', foreground: strip(c.attribute) },
    { token: 'attribute.value', foreground: strip(c.string) },
    { token: 'delimiter', foreground: strip(c.punctuation) },
    { token: 'operator', foreground: strip(c.punctuation) },
    { token: 'annotation', foreground: strip(c.type) },
    { token: 'invalid', foreground: strip(c.invalid) },
    { token: 'string.link', foreground: strip(c.link), fontStyle: 'underline' },
    { token: 'strong', fontStyle: 'bold' },
    { token: 'emphasis', fontStyle: 'italic' }
  ]
}

/** The editor's colours come from the same palette as before; the accent and surfaces follow the app's tokens, so every app theme shows. */
export function defineThemes(monaco: Monaco): void {
  for (const theme of ['dark', 'light'] as const) {
    const base = EDITOR_COLORS[theme]
    const accent = resolveColor('var(--accent)', '#4f8cff')
    const danger = resolveColor('var(--danger)', '#f44747')
    const border = resolveColor('var(--border)', theme === 'dark' ? '#3c3c3c' : '#d4d4d4')
    const surface = resolveColor('var(--surface)', theme === 'dark' ? '#252526' : '#f3f3f3')
    const text = resolveColor('var(--text)', base.foreground)
    const hex = (value: string): string => toHex(resolveColor(value, value))
    monaco.editor.defineTheme(themeName(theme), {
      base: theme === 'dark' ? 'vs-dark' : 'vs',
      inherit: true,
      rules: tokenRules(theme),
      colors: {
        'editor.background': hex(base.background),
        'editor.foreground': hex(base.foreground),
        'editorLineNumber.foreground': hex(base.gutter),
        'editorLineNumber.activeForeground': hex(base.gutterActive),
        'editorCursor.foreground': hex(base.caret),
        'editor.selectionBackground': hex(base.selection),
        'editor.inactiveSelectionBackground': hex(base.selection) + '99',
        'editor.lineHighlightBackground': hex(base.activeLine),
        'editor.lineHighlightBorder': '#00000000',
        'editor.selectionHighlightBackground': toHex(withAlpha(accent, 0.16)),
        'editor.wordHighlightBackground': toHex(withAlpha(accent, 0.14)),
        'editorBracketMatch.background': toHex(withAlpha(accent, 0.22)),
        'editorBracketMatch.border': '#00000000',
        'editor.findMatchBackground': toHex(withAlpha(accent, 0.45)),
        'editor.findMatchHighlightBackground': toHex(withAlpha(accent, 0.25)),
        'editorGutter.background': hex(base.background),
        'editorIndentGuide.background1': toHex(withAlpha(text, 0.1)),
        'editorIndentGuide.activeBackground1': toHex(withAlpha(text, 0.25)),
        'editorWidget.background': toHex(surface),
        'editorWidget.border': toHex(border),
        'editorHoverWidget.background': toHex(surface),
        'editorHoverWidget.border': toHex(border),
        'editorSuggestWidget.background': toHex(surface),
        'editorSuggestWidget.border': toHex(border),
        'editorSuggestWidget.selectedBackground': toHex(withAlpha(accent, 0.28)),
        'focusBorder': toHex(withAlpha(accent, 0.6)),
        'editorStickyScroll.background': hex(base.background),
        'editorStickyScrollHover.background': toHex(withAlpha(accent, 0.12)),
        'diffEditor.insertedLineBackground': toHex(withAlpha(accent, 0.12)),
        'diffEditor.insertedTextBackground': toHex(withAlpha(accent, 0.2)),
        'diffEditor.removedLineBackground': toHex(withAlpha(danger, 0.12)),
        'diffEditor.removedTextBackground': toHex(withAlpha(danger, 0.2)),
        'editorError.foreground': toHex(danger),
        'scrollbarSlider.background': toHex(withAlpha(text, 0.18)),
        'scrollbarSlider.hoverBackground': toHex(withAlpha(text, 0.3)),
        'scrollbarSlider.activeBackground': toHex(withAlpha(text, 0.4)),
        'minimap.background': hex(base.background)
      }
    })
  }
}

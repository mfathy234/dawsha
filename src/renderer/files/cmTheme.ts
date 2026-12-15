import { EditorView } from '@codemirror/view'
import type { Extension } from '@codemirror/state'
import { syntaxHighlighting } from '@codemirror/language'
import { EDITOR_COLORS } from '../../shared/syntaxPalette'
import { highlightStyleFor } from './syntaxTheme'

export const CODE_FONT = "'Cascadia Code', 'JetBrains Mono', var(--font-mono)"

// The editor looks like VS Code: Dark+ on a dark theme, Light+ on a light one, whatever the app's accent is.
export function baseTheme(dark: boolean): Extension {
  const colors = EDITOR_COLORS[dark ? 'dark' : 'light']
  return [
    EditorView.theme(
    {
      '&': { height: '100%', color: colors.foreground, backgroundColor: colors.background, fontSize: 'var(--editor-font-size, 13px)' },
      '&.cm-focused': { outline: 'none' },
      '.cm-scroller': { fontFamily: CODE_FONT, lineHeight: '1.7', overflow: 'auto' },
      '.cm-content': { caretColor: colors.caret, padding: '8px 0', fontVariantLigatures: 'none', fontFeatureSettings: '"liga" 0, "calt" 0' },
      '.cm-line': { padding: '0 16px 0 14px' },
      '.cm-gutters': { backgroundColor: colors.background, color: colors.gutter, border: 'none' },
      '.cm-lineNumbers .cm-gutterElement': { padding: '0 10px 0 16px', minWidth: '3ch', opacity: '0.55' },
      '.cm-lineNumbers .cm-gutterElement.cm-activeLineGutter': { opacity: '1', color: colors.gutterActive, fontWeight: '700' },
      '.cm-activeLine': { backgroundColor: colors.activeLine, border: 'none', outline: 'none' },
      '.cm-activeLineGutter': { backgroundColor: 'transparent' },
      '.cm-cursor': { borderLeftColor: colors.caret },
      '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection': {
        backgroundColor: colors.selection
      },
      '.cm-selectionMatch': { backgroundColor: 'color-mix(in srgb, var(--accent) 16%, transparent)' },
      '.cm-matchingBracket': { backgroundColor: 'color-mix(in srgb, var(--accent) 22%, transparent)', outline: 'none' },
      '.cm-panels': { backgroundColor: 'var(--surface)', color: 'var(--text)', border: 'none' },
      '.cm-panels input, .cm-panels button': { fontFamily: 'inherit' },
      '&.cm-merge-b .cm-changedLine, &.cm-merge-b .cm-inlineChangedLine': { backgroundColor: 'color-mix(in srgb, var(--accent) 12%, transparent)' },
      '.cm-deletedChunk': { backgroundColor: 'color-mix(in srgb, var(--danger) 12%, transparent)', paddingLeft: '8px' },
      '.cm-changeGutter': { width: '2px', paddingLeft: '0' },
      '&.cm-merge-b .cm-changedLineGutter': { background: 'var(--accent) !important' },
      '.cm-deletedLineGutter': { background: 'var(--danger) !important' }
    },
    { dark }
    ),
    syntaxHighlighting(highlightStyleFor(dark ? 'dark' : 'light'))
  ]
}

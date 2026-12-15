import type * as Api from '../../../../node_modules/monaco-editor/esm/vs/editor/editor.api.js'

/** Over this size a file opens in plain mode: no tokens, no minimap, no folding, no sticky scroll. */
export const PLAIN_MODE_BYTES = 2 * 1024 * 1024

const LINE_HEIGHT_RATIO = 1.6

export interface LookOptions {
  plain: boolean
  wrap: boolean
  fontSize: number
  readOnly: boolean
  theme: string
  font: string
}

/** The editor options both the file view and the Changes view start from. */
export function editorOptionsFor(look: LookOptions): Api.editor.IStandaloneEditorConstructionOptions {
  return {
    theme: look.theme,
    readOnly: look.readOnly,
    domReadOnly: false,
    automaticLayout: true,
    fontFamily: look.font,
    fontSize: look.fontSize,
    lineHeight: Math.round(look.fontSize * LINE_HEIGHT_RATIO),
    fontLigatures: false,
    wordWrap: look.wrap ? 'on' : 'off',
    glyphMargin: true,
    minimap: { enabled: false },
    scrollBeyondLastLine: false,
    padding: { top: 8, bottom: 8 },
    renderLineHighlight: 'line',
    fixedOverflowWidgets: true,
    contextmenu: true,
    folding: !look.plain,
    stickyScroll: { enabled: !look.plain, maxLineCount: 4 },
    occurrencesHighlight: look.plain ? 'off' : 'singleFile',
    matchBrackets: look.plain ? 'never' : 'always',
    bracketPairColorization: { enabled: false },
    guides: { indentation: !look.plain, bracketPairs: false },
    selectionHighlight: !look.plain,
    quickSuggestions: false,
    suggestOnTriggerCharacters: false,
    parameterHints: { enabled: false },
    links: false,
    colorDecorators: false,
    unicodeHighlight: { ambiguousCharacters: false, invisibleCharacters: false, nonBasicASCII: false },
    renderWhitespace: 'none',
    smoothScrolling: false,
    cursorSmoothCaretAnimation: 'off',
    accessibilitySupport: 'auto',
    largeFileOptimizations: true,
    maxTokenizationLineLength: 20_000,
    scrollbar: { useShadows: false, verticalScrollbarSize: 12, horizontalScrollbarSize: 12 },
    multiCursorModifier: 'alt',
    dragAndDrop: true
  }
}

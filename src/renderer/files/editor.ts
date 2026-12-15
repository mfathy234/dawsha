import { Compartment, EditorSelection, EditorState, type Extension } from '@codemirror/state'
import { EditorView, drawSelection, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers } from '@codemirror/view'
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands'
import { bracketMatching, codeFolding, ensureSyntaxTree, foldGutter, foldKeymap, indentUnit } from '@codemirror/language'
import { highlightSelectionMatches, searchKeymap } from '@codemirror/search'
import { getChunks, unifiedMergeView } from '@codemirror/merge'
import { nextDiagnostic, previousDiagnostic } from '@codemirror/lint'
import { loadLanguage } from './languages'
import { languageKey } from './languageInfo'
import { outlineResult } from './outline'
import { csharpOutline } from './csharpOutline'
import { flashLine, navExtensions, setInline } from './editorNav'
import { problemExtensions, showProblems } from './editorProblems'
import { indentGuides } from './indentGuides'
import { nextChangeStart } from './changeStep'
import { hoverInfo } from './hoverTip'
import { stickyScroll } from './stickyScroll'
import type { IndentSettings } from './indentRules'
import type { ProblemMark } from './problemMarks'
import { identifierAt } from './symbolAt'
import { annotationExtension } from './cmAnnotations'
import { baseTheme } from './cmTheme'
import { addedLinesOf } from './reviewEditor'
import type { CursorInfo, EditorAnnotations, EditorOptions, FileEditor, HoverProvider, InlineSpec, OutlineItem, SideBySideFactory } from './editorApi'
import { createCmDecorations } from './cmDecorations'
import { eolFor, resetEol, textForSave } from './editorText'

// Ctrl+G is Go to Line in Files, so the search keymap loses its find-next binding (F3 still finds next).
const searchKeys = searchKeymap.filter((binding) => binding.key !== 'Mod-g' && binding.key !== 'Mod-Alt-g')

const OUTLINE_RETRY_MS = 20
const OUTLINE_GIVE_UP_MS = 15_000
const OUTLINE_SLICE_MS = 40
const FLASH_MS = 900

// readOnly + editable keeps selection, Ctrl+A/C and the native context menu working while blocking edits
const accessFor = (readOnly: boolean): Extension => [EditorState.readOnly.of(readOnly), EditorView.editable.of(true)]

export const loadSideBySide = (): Promise<SideBySideFactory> => import('./sideBySide').then((module) => module.SideBySide)

export function createEditor(host: HTMLElement, options: EditorOptions): FileEditor {
  const language = new Compartment()
  const theme = new Compartment()
  const eol = new Compartment()
  const access = new Compartment()
  const merge = new Compartment()
  const annotations = new Compartment()
  const indent = new Compartment()
  const wrapping = new Compartment()
  const gotoListeners: Array<(pos: number) => void> = []
  let hoverProvider: HoverProvider | null = null
  let outlineOf: () => OutlineItem[] = () => []
  const csharp = languageKey(options.path) === 'csharp'
  let outlineTimer: number | undefined
  let inlineSpec: InlineSpec | null = null
  let inlineCount = 0
  const dirtyListeners: Array<() => void> = []
  const cursorListeners: Array<(info: CursorInfo) => void> = []
  const languageListeners: Array<() => void> = []
  const cursorOf = (state: EditorState): CursorInfo => {
    const main = state.selection.main
    const head = state.doc.lineAt(main.head)
    return {
      line: head.number,
      col: main.head - head.from + 1,
      startLine: state.doc.lineAt(main.from).number,
      endLine: state.doc.lineAt(main.empty ? main.to : main.to - 1).number,
      selected: main.to - main.from
    }
  }
  const decorations = createCmDecorations()
  let savedDoc = EditorState.create({ doc: options.text }).doc
  let readOnly = options.readOnly
  let showingChanges = false
  let destroyed = false
  let suppress = false

  const view = new EditorView({
    parent: host,
    state: EditorState.create({
      doc: options.text,
      extensions: [
        lineNumbers(),
        foldGutter(),
        codeFolding(),
        indentGuides(),
        navExtensions((pos) => {
          for (const cb of gotoListeners) cb(pos)
        }),
        problemExtensions,
        decorations.extension,
        hoverInfo(() => hoverProvider),
        stickyScroll(() => outlineOf()),
        EditorState.allowMultipleSelections.of(true),
        history(),
        drawSelection(),
        highlightActiveLine(),
        highlightActiveLineGutter(),
        wrapping.of(options.wrap ? EditorView.lineWrapping : []),
        bracketMatching(),
        highlightSelectionMatches(),
        keymap.of([...defaultKeymap, ...historyKeymap, ...searchKeys, ...foldKeymap, indentWithTab]),
        theme.of(baseTheme(options.theme === 'dark')),
        eol.of(eolFor(options.text)),
        language.of([]),
        access.of(accessFor(readOnly)),
        merge.of([]),
        annotations.of([]),
        indent.of([]),
        EditorView.updateListener.of((update) => {
          if (update.docChanged) inlineSpec = null
          if (update.docChanged && !suppress) for (const cb of dirtyListeners) cb()
          if (update.selectionSet || update.docChanged) for (const cb of cursorListeners) cb(cursorOf(update.state))
        })
      ]
    })
  })

  // A big file does not parse within the quick budget: keep parsing in slices and tell the outline when the tree is whole.
  const finishParse = (startedAt: number): void => {
    window.clearTimeout(outlineTimer)
    outlineTimer = window.setTimeout(() => {
      outlineTimer = undefined
      if (destroyed) return
      if (ensureSyntaxTree(view.state, view.state.doc.length, OUTLINE_SLICE_MS)) {
        for (const cb of languageListeners) cb()
      } else if (Date.now() - startedAt < OUTLINE_GIVE_UP_MS) finishParse(startedAt)
    }, OUTLINE_RETRY_MS)
  }
  const currentOutline = (): OutlineItem[] => {
    if (csharp) return csharpOutline(view.state.sliceDoc())
    const result = outlineResult(view.state)
    if (!result.complete && outlineTimer === undefined) finishParse(Date.now())
    return result.items
  }

  outlineOf = currentOutline

  void loadLanguage(options.path).then((ext) => {
    if (!ext || destroyed) return
    view.dispatch({ effects: language.reconfigure(ext) })
    for (const cb of languageListeners) cb()
  })

  return {
    setText(text) {
      suppress = true
      try {
        const nextDoc = view.state.toText(text)
        const next = nextDoc.toString()
        const current = view.state.doc.toString()
        let start = 0
        const shortest = Math.min(current.length, next.length)
        while (start < shortest && current.charCodeAt(start) === next.charCodeAt(start)) start += 1
        let tail = 0
        while (tail < shortest - start && current.charCodeAt(current.length - 1 - tail) === next.charCodeAt(next.length - 1 - tail)) tail += 1
        view.dispatch({
          changes: { from: start, to: current.length - tail, insert: nextDoc.slice(start, next.length - tail) },
          effects: resetEol(text)
        })
      } finally {
        suppress = false
      }
    },
    getText: () => textForSave(view.state),
    isModified: () => !view.state.doc.eq(savedDoc),
    markSaved() {
      savedDoc = view.state.doc
    },
    rebaseSaved(text) {
      savedDoc = view.state.toText(text)
    },
    savePoint() {
      const point = view.state.doc
      return () => {
        savedDoc = point
      }
    },
    changesVersion: () => 0,
    onChanges() {},
    docText: () => view.state.sliceDoc(),
    setTheme(next) {
      view.dispatch({ effects: theme.reconfigure(baseTheme(next === 'dark')) })
    },
    setWrap(wrap) {
      view.dispatch({ effects: wrapping.reconfigure(wrap ? EditorView.lineWrapping : []) })
      view.requestMeasure()
    },
    setReadOnly(next) {
      readOnly = next
      view.dispatch({ effects: access.reconfigure(accessFor(readOnly || showingChanges)) })
    },
    showChanges(baseText) {
      showingChanges = true
      view.dom.classList.add('diff')
      view.dispatch({
        effects: [
          merge.reconfigure(unifiedMergeView({ original: baseText ?? '', mergeControls: false, highlightChanges: true, gutter: true, syntaxHighlightDeletions: true })),
          access.reconfigure(accessFor(true))
        ]
      })
    },
    showFile() {
      showingChanges = false
      view.dom.classList.remove('diff')
      view.dispatch({ effects: [merge.reconfigure([]), access.reconfigure(accessFor(readOnly))] })
    },
    annotate(spec: EditorAnnotations) {
      view.dispatch({ effects: annotations.reconfigure(annotationExtension(spec)) })
    },
    addedLines() {
      return addedLinesOf(view.state)
    },
    lineAt: (pos) => view.state.doc.lineAt(pos).number,
    lineCount: () => view.state.doc.lines,
    lineText: (line) => view.state.doc.line(Math.min(Math.max(line, 1), view.state.doc.lines)).text,
    length: () => view.state.doc.length,
    positionAt(offset) {
      const info = view.state.doc.lineAt(Math.min(Math.max(offset, 0), view.state.doc.length))
      return { line: info.number, column: Math.min(Math.max(offset, 0), view.state.doc.length) - info.from + 1 }
    },
    onDirty(cb) {
      dirtyListeners.push(cb)
    },
    onCursor(cb) {
      cursorListeners.push(cb)
    },
    onLanguage(cb) {
      languageListeners.push(cb)
    },
    cursor: () => cursorOf(view.state),
    outline: currentOutline,
    reveal(pos) {
      view.dispatch({ selection: { anchor: pos }, effects: EditorView.scrollIntoView(pos, { y: 'start', yMargin: 24 }) })
      view.focus()
    },
    focus: () => view.focus(),
    identifierAt: (pos) => identifierAt(view.state, pos),
    cursorPos: () => view.state.selection.main.head,
    selection() {
      const { anchor, head } = view.state.selection.main
      return { anchor, head }
    },
    setSelection(anchor, head = anchor) {
      view.dispatch({ selection: { anchor, head } })
    },
    revealRange(from, to) {
      view.dispatch({ effects: EditorView.scrollIntoView(EditorSelection.range(from, to), { y: 'center' }) })
    },
    setVisible(visible) {
      view.dom.hidden = !visible
    },
    clientRect: () => view.dom.getBoundingClientRect(),
    isTypingTarget(target) {
      const content = target.closest('.cm-content')
      return content !== null && view.dom.contains(content) && content.getAttribute('aria-readonly') !== 'true'
    },
    posAt(line, column) {
      const info = view.state.doc.line(Math.min(Math.max(line, 1), view.state.doc.lines))
      return info.from + Math.min(Math.max(column - 1, 0), info.length)
    },
    jumpTo(pos, jump = {}) {
      view.dispatch({ selection: { anchor: pos }, effects: EditorView.scrollIntoView(pos, { y: 'center' }) })
      if (jump.focus !== false) view.focus()
    },
    showInline(line, build) {
      inlineCount += 1
      inlineSpec = { id: inlineCount, line, build }
      view.dispatch({ effects: setInline.of(inlineSpec) })
    },
    clearInline() {
      if (!inlineSpec) return
      inlineSpec = null
      view.dispatch({ effects: setInline.of(null) })
    },
    inlineLine: () => inlineSpec?.line ?? null,
    flash(line) {
      view.dispatch({ effects: flashLine.of(line) })
      window.setTimeout(() => {
        if (!destroyed) view.dispatch({ effects: flashLine.of(null) })
      }, FLASH_MS)
    },
    setProblems: (marks) => showProblems(view, marks),
    setIndent(settings) {
      view.dispatch({ effects: indent.reconfigure(settings ? [indentUnit.of(settings.unit), EditorState.tabSize.of(settings.tabSize)] : []) })
    },
    onGoto(cb) {
      gotoListeners.push(cb)
    },
    setHover(provider) {
      hoverProvider = provider
    },
    stepChange(direction, fromEdge = false) {
      const starts = (getChunks(view.state)?.chunks ?? []).map((chunk) => chunk.fromB)
      const here = fromEdge ? (direction === 1 ? -1 : Number.POSITIVE_INFINITY) : view.state.doc.lineAt(view.state.selection.main.head).from
      const target = nextChangeStart(starts, here, direction)
      if (target === null) return false
      view.dispatch({ selection: { anchor: target }, effects: EditorView.scrollIntoView(target, { y: 'center' }), userEvent: 'select.byChunk' })
      return true
    },
    stepProblem: (direction) => (direction === 1 ? nextDiagnostic(view) : previousDiagnostic(view)),
    setDecorations: (layer, items) => decorations.setDecorations(view, layer, items),
    onGutterClick: (cb) => decorations.onGutterClick(cb),
    addZone: (afterLine, element, heightPx = 80) => decorations.addZone(view, afterLine, element, heightPx),
    revealLine(line, mode = 'center') {
      const info = view.state.doc.line(Math.min(Math.max(Math.trunc(line), 1), view.state.doc.lines))
      view.dispatch({ effects: EditorView.scrollIntoView(info.from, { y: mode === 'center' ? 'center' : 'start', yMargin: mode === 'center' ? 0 : 24 }) })
    },
    selectedText() {
      const { from, to } = view.state.selection.main
      return view.state.sliceDoc(from, to)
    },
    destroy() {
      destroyed = true
      window.clearTimeout(outlineTimer)
      view.destroy()
    }
  }
}

import type * as Api from '../../../../node_modules/monaco-editor/esm/vs/editor/editor.api.js'
import { CODE_FONT } from '../cmTheme'
import type {
  CursorInfo, DecorationKind, EditorAnnotations, EditorDecoration, EditorOptions, FileEditor, HoverProvider, Identifier, InlineSpec, OutlineItem
} from '../editorApi'
import type { IndentSettings } from '../indentRules'
import { markersFor, type ProblemMark } from './problemMarkers'
import { LineEndings } from './eol'
import { identifierIn } from './identifier'
import { outlineFor } from './symbols'
import { outlineFromSymbols } from './serverOutline'
import { LspClient } from '../lsp/lspClient'
import { lspApi } from '../lsp/lspApi'
import { lspStore } from '../lsp/lspStore'
import { resolveLspFile } from '../lsp/lspWorkspace'
import { lspLanguageFor } from '../../../shared/lsp'
import { defineThemes, themeName } from './theme'
import { InlineChanges } from './inlineChanges'
import { addZone } from './zones'
import { decorationOptions, GUTTER_KINDS } from './decorations'
import type { Monaco } from './runtime'
import { PLAIN_MODE_BYTES, editorOptionsFor } from './options'

type ICodeEditor = Api.editor.ICodeEditor
type ITextModel = Api.editor.ITextModel

const BREAKPOINT_KINDS: ReadonlySet<DecorationKind> = new Set<DecorationKind>(['breakpoint', 'breakpoint-disabled', 'breakpoint-condition', 'logpoint', 'run-entry'])
const FLASH_MS = 900
const PROBLEM_OWNER = 'dawsha-problems'
const INLINE_DETAILS_MIN_WIDTH = 720

let modelCount = 0

export function createMonacoEditor(monaco: Monaco, host: HTMLElement, options: EditorOptions): FileEditor {
  const endings = new LineEndings(options.text)
  const plain = options.text.length > PLAIN_MODE_BYTES
  modelCount += 1
  const fileUri = options.folder ? monaco.Uri.file(`${options.folder.replace(/\\/g, '/').replace(/\/+$/, '')}/${options.projectPath ?? options.path}`) : monaco.Uri.from({ scheme: 'dawsha-file', authority: String(modelCount), path: `/${options.path}` })
  const uri = monaco.editor.getModel(fileUri) ? fileUri.with({ query: `view=${modelCount}` }) : fileUri
  const model: ITextModel = monaco.editor.createModel(LineEndings.normalise(options.text), plain ? 'plaintext' : undefined, uri)
  const codeHost = document.createElement('div')
  codeHost.className = 'monaco-code-host'
  host.append(codeHost)

  let readOnly = options.readOnly
  let destroyed = false
  let suppress = false
  let savedVersion = model.getAlternativeVersionId()
  let savedText: string | null = null
  let hoverProvider: HoverProvider | null = null
  let outlineCache: { version: number; items: OutlineItem[] } | null = null
  let serverOutline: { version: number; items: OutlineItem[] } | null = null
  let outlineTimer: number | undefined
  let inlineSpec: InlineSpec | null = null
  let inlineCount = 0
  let removeInline: (() => void) | null = null
  let flashTimer: number | undefined
  const dirtyListeners: Array<() => void> = []
  const changesListeners: Array<() => void> = []
  const cursorListeners: Array<(info: CursorInfo) => void> = []
  const languageListeners: Array<() => void> = []
  const gotoListeners: Array<(pos: number) => void> = []
  const gutterListeners = new Set<(line: number, decoration: DecorationKind | null, event: MouseEvent) => void>()
  const layers = new Map<string, readonly EditorDecoration[]>()
  const collections = new Map<string, Api.editor.IEditorDecorationsCollection>()
  const wired = new Set<ICodeEditor>()
  const subscriptions: Api.IDisposable[] = []

  const fontSize = (): number => Number.parseFloat(getComputedStyle(host).getPropertyValue('--editor-font-size')) || 13
  const monacoOptions = (): Api.editor.IEditorConstructionOptions => editorOptionsFor({ plain, wrap: options.wrap === true, fontSize: fontSize(), readOnly, theme: themeName(options.theme), font: CODE_FONT })

  const editor = monaco.editor.create(codeHost, { ...monacoOptions(), model })
  let inlineDetails = true
  editor.onDidLayoutChange((layout) => {
    const room = layout.width >= INLINE_DETAILS_MIN_WIDTH
    if (room === inlineDetails) return
    inlineDetails = room
    editor.updateOptions({ suggest: { showInlineDetails: room } })
  })
  let current: ICodeEditor = editor
  let changes: InlineChanges | null = null
  let pendingStep: { direction: 1 | -1; fromEdge: boolean } | null = null

  const cursorOf = (target: ICodeEditor): CursorInfo => {
    const selection = target.getSelection() ?? new monaco.Selection(1, 1, 1, 1)
    const empty = selection.isEmpty()
    const endLine = !empty && selection.endColumn === 1 && selection.endLineNumber > selection.startLineNumber ? selection.endLineNumber - 1 : selection.endLineNumber
    return {
      line: selection.positionLineNumber,
      col: selection.positionColumn,
      startLine: selection.startLineNumber,
      endLine,
      selected: empty ? 0 : model.getValueLengthInRange(selection)
    }
  }

  const offsetOf = (line: number, column: number): number => model.getOffsetAt(model.validatePosition({ lineNumber: line, column }))
  const positionOf = (offset: number): Api.Position => model.getPositionAt(Math.min(Math.max(offset, 0), model.getValueLength()))

  const wire = (target: ICodeEditor): void => {
    if (wired.has(target)) return
    wired.add(target)
    subscriptions.push(
      target.onDidChangeCursorSelection(() => {
        if (target !== current) return
        const info = cursorOf(target)
        for (const cb of cursorListeners) cb(info)
      }),
      target.onMouseDown((event) => {
        const type = event.target.type
        const position = event.target.position
        if (position && (type === monaco.editor.MouseTargetType.GUTTER_GLYPH_MARGIN || type === monaco.editor.MouseTargetType.GUTTER_LINE_NUMBERS)) {
          const onGlyph = type === monaco.editor.MouseTargetType.GUTTER_GLYPH_MARGIN
          const kind = (onGlyph ? glyphKindOf(event.target.element) ?? gutterKindAt(position.lineNumber) : gutterKindAt(position.lineNumber, BREAKPOINT_KINDS))
          for (const cb of gutterListeners) cb(position.lineNumber, kind, event.event.browserEvent)
          return
        }
        const primary = event.event.ctrlKey || event.event.metaKey
        if (!primary || !position || event.event.leftButton !== true || type !== monaco.editor.MouseTargetType.CONTENT_TEXT) return
        const offset = offsetOf(position.lineNumber, position.column)
        if (!identifierIn(model.getLineContent(position.lineNumber), position.column - 1)) return
        event.event.preventDefault()
        event.event.stopPropagation()
        for (const cb of gotoListeners) cb(offset)
      })
    )
  }
  wire(editor)

  const gutterKindAt = (line: number, only: ReadonlySet<DecorationKind> = GUTTER_KINDS): DecorationKind | null => {
    for (const items of layers.values()) {
      for (const item of items) if (item.line === line && only.has(item.kind)) return item.kind
    }
    return null
  }
  const glyphKindOf = (element: Element | null): DecorationKind | null => {
    for (const name of element?.classList ?? []) {
      const kind = name.startsWith('cm-deco-') ? name.slice('cm-deco-'.length) as DecorationKind : null
      if (kind && GUTTER_KINDS.has(kind)) return kind
    }
    return null
  }

  subscriptions.push(
    model.onDidChangeContent((event) => {
      endings.apply(event.changes.map((change) => ({ offset: change.rangeOffset, length: change.rangeLength, text: change.text })))
      outlineCache = null
      if (removeInline && inlineSpec) clearInlineBlock()
      if (!suppress) for (const cb of dirtyListeners) cb()
    }),
    model.onDidChangeLanguage(() => {
      outlineCache = null
      for (const cb of languageListeners) cb()
    })
  )

  const serverClient = new LspClient(lspApi)
  const refreshServerOutline = async (): Promise<void> => {
    const context = resolveLspFile(model.uri.fsPath)
    if (destroyed || plain || !context || !lspLanguageFor(context.path)) return
    const version = model.getVersionId()
    const raw = await serverClient.request(context, 'textDocument/documentSymbol', {})
    if (destroyed || !raw || model.getVersionId() !== version) return
    serverOutline = { version, items: outlineFromSymbols(raw, offsetOf) }
    for (const cb of languageListeners) cb()
  }
  let outlineStale = false
  const scheduleServerOutline = (delay: number): void => {
    window.clearTimeout(outlineTimer)
    if (codeHost.getClientRects().length === 0) {
      outlineStale = true
      return
    }
    outlineStale = false
    outlineTimer = window.setTimeout(() => void refreshServerOutline(), delay)
  }
  subscriptions.push(
    model.onDidChangeContent(() => scheduleServerOutline(700)),
    { dispose: lspStore.subscribe((event) => { if (event.kind === 'state' && event.folder === resolveLspFile(model.uri.fsPath)?.folder) scheduleServerOutline(200) }) }
  )
  scheduleServerOutline(900)

  // The tokenizer loads lazily; the outline and the status bar learn the language once it is known.
  queueMicrotask(() => {
    if (!destroyed) for (const cb of languageListeners) cb()
  })

  const hoverRegistration = monaco.languages.registerHoverProvider('*', {
    async provideHover(target, position) {
      const ask = hoverProvider
      if (!ask || target !== model) return null
      const found = identifierIn(model.getLineContent(position.lineNumber), position.column - 1)
      if (!found) return null
      const tip = await ask(offsetOf(position.lineNumber, found.from + 1)).catch(() => null)
      if (!tip || tip.display.trim() === '') return null
      const contents = [{ value: `\`\`\`\n${tip.display}\n\`\`\`` }]
      if (tip.documentation.trim() !== '') contents.push({ value: tip.documentation.trim() })
      if (tip.byName) contents.push({ value: '_Best match by name_' })
      return { range: new monaco.Range(position.lineNumber, found.from + 1, position.lineNumber, found.to + 1), contents }
    }
  })

  const clearInlineBlock = (): void => {
    inlineSpec = null
    removeInline?.()
    removeInline = null
  }

  const stepNow = (direction: 1 | -1, fromEdge: boolean): boolean => {
    const lines = changes?.startLines() ?? []
    const here = fromEdge ? (direction === 1 ? -1 : Number.POSITIVE_INFINITY) : (current.getPosition()?.lineNumber ?? 1)
    const target = direction === 1 ? lines.find((line) => line > here) : [...lines].reverse().find((line) => line < here)
    if (target === undefined) return false
    current.setPosition({ lineNumber: target, column: 1 })
    current.revealLineInCenter(target)
    return true
  }

  const zoneOn = (target: ICodeEditor, afterLine: number, element: HTMLElement, height: number): (() => void) => addZone(target, () => model.getLineCount(), afterLine, element, height)

  const applyLayer = (layer: string): void => {
    const items = layers.get(layer) ?? []
    const collection = collections.get(layer) ?? current.createDecorationsCollection()
    collections.set(layer, collection)
    const ordinary = items.filter((item) => !item.kind.startsWith('diagnostic-'))
    collection.set(ordinary.filter((item) => item.line >= 1 && item.line <= model.getLineCount()).map((item) => decorationOptions(monaco, item, model, layer)))
    const markers = items.filter((item) => item.kind.startsWith('diagnostic-')).map((item) => ({
      severity: item.kind === 'diagnostic-error' ? monaco.MarkerSeverity.Error : item.kind === 'diagnostic-warning' ? monaco.MarkerSeverity.Warning : monaco.MarkerSeverity.Info,
      message: item.hover ?? '',
      startLineNumber: item.line,
      startColumn: item.column ?? 1,
      endLineNumber: item.endLine ?? item.line,
      endColumn: item.endColumn ?? model.getLineMaxColumn(Math.min(item.endLine ?? item.line, model.getLineCount()))
    }))
    monaco.editor.setModelMarkers(model, `dawsha-layer-${layer}`, markers)
  }

  const move = (target: ICodeEditor, position: Api.IPosition, how: 'center' | 'top'): void => {
    if (how === 'top') target.revealPositionNearTop(position)
    else target.revealPositionInCenter(position)
  }

  const api: FileEditor = {
    setText(text) {
      suppress = true
      try {
        const next = LineEndings.normalise(text)
        const before = model.getValue()
        let start = 0
        const shortest = Math.min(before.length, next.length)
        while (start < shortest && before.charCodeAt(start) === next.charCodeAt(start)) start += 1
        let tail = 0
        while (tail < shortest - start && before.charCodeAt(before.length - 1 - tail) === next.charCodeAt(next.length - 1 - tail)) tail += 1
        if (start + tail < Math.max(before.length, next.length) || before !== next) {
          const from = positionOf(start)
          const to = positionOf(before.length - tail)
          model.pushEditOperations([], [{ range: new monaco.Range(from.lineNumber, from.column, to.lineNumber, to.column), text: next.slice(start, next.length - tail) }], () => null)
        }
        endings.reset(text)
      } finally {
        suppress = false
      }
    },
    getText: () => endings.toDisk(model.getValue()),
    docText: () => model.getValue(),
    isModified: () => (savedText === null ? model.getAlternativeVersionId() !== savedVersion : model.getValue() !== savedText),
    markSaved() {
      savedVersion = model.getAlternativeVersionId()
      savedText = null
    },
    rebaseSaved(text) {
      savedText = LineEndings.normalise(text)
    },
    savePoint() {
      const point = model.getAlternativeVersionId()
      return () => {
        savedVersion = point
        savedText = null
      }
    },
    setReadOnly(next) {
      readOnly = next
      current.updateOptions({ readOnly: readOnly || changes !== null })
    },
    setTheme(next) {
      options.theme = next
      defineThemes(monaco)
      monaco.editor.setTheme(themeName(next))
    },
    setWrap(wrap) {
      options.wrap = wrap
      const size = fontSize()
      editor.updateOptions({ wordWrap: wrap ? 'on' : 'off', fontSize: size, lineHeight: Math.round(size * 1.6) })
      changes?.updateOptions({ wordWrap: wrap ? 'on' : 'off', fontSize: size, lineHeight: Math.round(size * 1.6) })
      editor.layout()
    },
    showChanges(baseText) {
      if (changes) return
      changes = new InlineChanges(monaco, { model, codeHost, host, baseText: baseText ?? '', options: () => ({ ...monacoOptions(), readOnly: true }), onWire: wire, getEndings: () => endings, notify: () => {
        for (const cb of changesListeners) cb()
        if (pendingStep && changes?.ready()) {
          const step = pendingStep
          pendingStep = null
          stepNow(step.direction, step.fromEdge)
        }
      } })
      codeHost.hidden = true
      current = changes.modified
      wire(current)
      current.setSelection(editor.getSelection() ?? new monaco.Selection(1, 1, 1, 1))
      for (const layer of layers.keys()) applyLayer(layer)
    },
    showFile() {
      if (!changes) return
      const selection = current.getSelection()
      changes.dispose()
      changes = null
      pendingStep = null
      current = editor
      codeHost.hidden = false
      if (selection) editor.setSelection(selection)
      editor.layout()
      for (const layer of layers.keys()) applyLayer(layer)
    },
    annotate(spec: EditorAnnotations) {
      changes?.annotate(spec)
    },
    addedLines: () => changes?.addedLines() ?? [],
    changesVersion: () => changes?.version() ?? 0,
    onChanges(cb) {
      changesListeners.push(cb)
    },
    lineAt: (pos) => positionOf(pos).lineNumber,
    lineCount: () => model.getLineCount(),
    lineText: (line) => model.getLineContent(Math.min(Math.max(line, 1), model.getLineCount())),
    length: () => model.getValueLength(),
    positionAt(offset) {
      const position = positionOf(offset)
      return { line: position.lineNumber, column: position.column }
    },
    posAt: (line, column) => offsetOf(line, column),
    onDirty(cb) {
      dirtyListeners.push(cb)
    },
    onCursor(cb) {
      cursorListeners.push(cb)
    },
    onLanguage(cb) {
      languageListeners.push(cb)
    },
    cursor: () => cursorOf(current),
    cursorPos() {
      const position = current.getPosition()
      return position ? offsetOf(position.lineNumber, position.column) : 0
    },
    selection() {
      const selection = current.getSelection()
      if (!selection) return { anchor: 0, head: 0 }
      return { anchor: offsetOf(selection.selectionStartLineNumber, selection.selectionStartColumn), head: offsetOf(selection.positionLineNumber, selection.positionColumn) }
    },
    setSelection(anchor, head = anchor) {
      const from = positionOf(anchor)
      const to = positionOf(head)
      current.setSelection(new monaco.Selection(from.lineNumber, from.column, to.lineNumber, to.column))
    },
    selectedText() {
      const selection = current.getSelection()
      return selection && !selection.isEmpty() ? model.getValueInRange(selection) : ''
    },
    outline() {
      const version = model.getVersionId()
      if (serverOutline?.version === version && serverOutline.items.length > 0) return serverOutline.items
      if (outlineCache?.version !== version) outlineCache = { version, items: outlineFor(model.getValue(), model.getLanguageId()) }
      return outlineCache.items
    },
    reveal(pos) {
      const position = positionOf(pos)
      current.setPosition(position)
      move(current, position, 'top')
      current.focus()
    },
    revealRange(from, to) {
      const start = positionOf(from)
      const end = positionOf(to)
      current.revealRangeInCenter(new monaco.Range(start.lineNumber, start.column, end.lineNumber, end.column))
    },
    jumpTo(pos, jump = {}) {
      const position = positionOf(pos)
      current.setPosition(position)
      move(current, position, 'center')
      if (jump.focus !== false) current.focus()
    },
    focus: () => {
      current.focus()
      if (outlineStale) scheduleServerOutline(200)
    },
    setVisible(visible) {
      host.hidden = !visible
      if (visible) {
        current.layout()
        if (outlineStale) scheduleServerOutline(200)
      }
    },
    clientRect: () => (current.getDomNode() ?? codeHost).getBoundingClientRect(),
    isTypingTarget(target) {
      const dom = current.getDomNode()
      if (!dom || !dom.contains(target)) return false
      return !(readOnly || changes !== null) && (target.classList.contains('inputarea') || target.closest('.view-lines') !== null)
    },
    destroy() {
      destroyed = true
      window.clearTimeout(flashTimer)
      window.clearTimeout(outlineTimer)
      hoverRegistration.dispose()
      for (const subscription of subscriptions) subscription.dispose()
      changes?.dispose()
      removeInline?.()
      for (const layer of layers.keys()) monaco.editor.setModelMarkers(model, `dawsha-layer-${layer}`, [])
      monaco.editor.setModelMarkers(model, PROBLEM_OWNER, [])
      editor.dispose()
      model.dispose()
      codeHost.remove()
    },
    identifierAt(pos) {
      const position = positionOf(pos)
      const found = identifierIn(model.getLineContent(position.lineNumber), position.column - 1)
      if (!found) return null
      const result: Identifier = { name: found.name, from: offsetOf(position.lineNumber, found.from + 1), to: offsetOf(position.lineNumber, found.to + 1) }
      return result
    },
    showInline(line, build) {
      clearInlineBlock()
      inlineCount += 1
      inlineSpec = { id: inlineCount, line, build }
      const width = Math.max(320, current.getLayoutInfo().contentWidth - 32)
      removeInline = zoneOn(current, line, build(width), 120)
    },
    clearInline: clearInlineBlock,
    inlineLine: () => inlineSpec?.line ?? null,
    flash(line) {
      if (line < 1 || line > model.getLineCount()) return
      const mark = current.createDecorationsCollection([{ range: new monaco.Range(line, 1, line, 1), options: { isWholeLine: true, className: 'cm-nav-flash' } }])
      window.clearTimeout(flashTimer)
      flashTimer = window.setTimeout(() => mark.clear(), FLASH_MS)
    },
    setProblems(marks) {
      monaco.editor.setModelMarkers(model, PROBLEM_OWNER, markersFor(monaco, model, marks))
      const errors = new Map<number, ProblemMark>()
      for (const mark of marks) if (mark.severity === 'error' && !errors.has(mark.line)) errors.set(mark.line, mark)
      api.setDecorations('problem-text', [...errors.values()].filter((mark) => mark.line >= 1 && mark.line <= model.getLineCount()).map((mark) => ({ line: mark.line, kind: 'inline-value' as const, after: `${mark.message} From your last run.` })))
    },
    setIndent(settings: IndentSettings | null) {
      if (settings) model.updateOptions({ tabSize: settings.tabSize, indentSize: settings.tabSize, insertSpaces: settings.unit !== '\t' })
    },
    onGoto(cb) {
      gotoListeners.push(cb)
    },
    setHover(provider) {
      hoverProvider = provider
    },
    stepChange: (direction, fromEdge = false) => {
      if (changes && !changes.ready()) {
        pendingStep = { direction, fromEdge }
        return true
      }
      return stepNow(direction, fromEdge)
    },
    stepProblem(direction) {
      const markers = monaco.editor.getModelMarkers({ resource: model.uri, owner: PROBLEM_OWNER })
      if (markers.length === 0) return false
      void current.getAction(direction === 1 ? 'editor.action.marker.next' : 'editor.action.marker.prev')?.run()
      return true
    },
    setDecorations(layer, items) {
      if (items.length === 0) layers.delete(layer)
      else layers.set(layer, items)
      applyLayer(layer)
    },
    onGutterClick(cb) {
      gutterListeners.add(cb)
      return () => {
        gutterListeners.delete(cb)
      }
    },
    addZone: (afterLine, element, heightPx = 80) => zoneOn(current, afterLine, element, heightPx),
    revealLine(line, mode = 'center') {
      if (mode === 'top') current.revealLineNearTop(line)
      else current.revealLineInCenter(line)
    }
  }
  return api
}

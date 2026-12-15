import { Compartment, EditorState, type Extension } from '@codemirror/state'
import { Decoration, EditorView, MatchDecorator, ViewPlugin, drawSelection, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers, placeholder, type DecorationSet, type ViewUpdate } from '@codemirror/view'
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands'
import { bracketMatching, codeFolding, foldGutter, foldKeymap, indentOnInput, indentUnit } from '@codemirror/language'
import { SearchQuery, findNext, highlightSelectionMatches, searchKeymap, setSearchQuery } from '@codemirror/search'
import { linter, type Diagnostic } from '@codemirror/lint'
import { h } from '../dom'
import { extensionOf, formatBody, jsonProblem, type BodyKind } from './bodyFormat'
import { graphqlLanguage } from './graphqlMode'
import { variableAt } from './variableTokens'

export interface CodeEditorOptions {
  text: string
  kind: BodyKind
  label: string
  readOnly?: boolean
  wrap?: boolean
  placeholder?: string
  /** Called with the new text after every edit. */
  onChange?: (text: string) => void
  /** Underline invalid JSON while the kind is json. */
  lintJson?: boolean
  /** Turns on {{variable}} highlighting (defined or not) and reports hovers over a variable. */
  variables?: VariableHooks
}

export interface VariableHooks {
  defined: (name: string) => boolean
  hover: (name: string, anchor: () => DOMRect) => void
  leave: () => void
}

export interface CodeEditor {
  el: HTMLElement
  text(): string
  setText(text: string): void
  setKind(kind: BodyKind): void
  /** Replaces the text with its pretty form. False when the text cannot be formatted. */
  format(): boolean
  /** Highlights and scrolls to the first match; an empty query clears it. */
  search(query: string): void
  focus(): void
  /** Moves the caret and the view to the start of the text. */
  scrollToStart(): void
  destroy(): void
}

interface Live {
  el: HTMLElement
  mounted: () => boolean
  destroy: () => void
}

const live = new Set<Live>()
const isLight = (): boolean => document.documentElement.dataset.kind === 'light'
const themeListeners = new Set<() => void>()
let watching = false

function watchTheme(): void {
  if (watching) return
  watching = true
  new MutationObserver(() => { for (const listener of themeListeners) listener() }).observe(document.documentElement, { attributes: true, attributeFilter: ['data-kind'] })
}

const quiet = EditorView.theme({
  '&': { backgroundColor: 'transparent', height: '100%' },
  '.cm-scroller': { lineHeight: '1.65' },
  '.cm-gutters': { backgroundColor: 'transparent' },
  '.cm-activeLine': { backgroundColor: 'color-mix(in srgb, var(--text) 5%, transparent)' },
  '.cm-hx-var': { color: 'var(--hx-green, var(--accent))', borderRadius: '2px', backgroundColor: 'color-mix(in srgb, var(--hx-green, var(--accent)) 12%, transparent)' },
  '.cm-hx-var.unset': { color: 'var(--hx-red, var(--danger))', backgroundColor: 'color-mix(in srgb, var(--hx-red, var(--danger)) 12%, transparent)' }
})

const definedMark = Decoration.mark({ class: 'cm-hx-var' })
const unsetMark = Decoration.mark({ class: 'cm-hx-var unset' })

function variableHighlight(defined: (name: string) => boolean): Extension {
  const matcher = new MatchDecorator({ regexp: /\{\{\s*([^{}\s][^{}\n]*?)\s*\}\}/g, decorate: (add, from, to, match) => add(from, to, defined(match[1]) ? definedMark : unsetMark) })
  return ViewPlugin.fromClass(class {
    decorations: DecorationSet
    constructor(view: EditorView) { this.decorations = matcher.createDeco(view) }
    update(update: ViewUpdate): void { this.decorations = matcher.updateDeco(update, this.decorations) }
  }, { decorations: (plugin) => plugin.decorations })
}

function variableHover(hooks: VariableHooks): Extension {
  return EditorView.domEventHandlers({
    mousemove(event, view) {
      const pos = view.posAtCoords({ x: event.clientX, y: event.clientY })
      const line = pos === null ? null : view.state.doc.lineAt(pos)
      const token = line && pos !== null ? variableAt(line.text, pos - line.from) : null
      if (!line || !token) {
        hooks.leave()
        return false
      }
      hooks.hover(token.name, () => {
        const start = view.coordsAtPos(line.from + token.from, 1)
        const end = view.coordsAtPos(line.from + token.to, -1)
        return start && end ? new DOMRect(start.left, start.top, Math.max(1, end.right - start.left), start.bottom - start.top) : view.dom.getBoundingClientRect()
      })
      return false
    },
    mouseleave() {
      hooks.leave()
      return false
    }
  })
}

function jsonLint(kind: () => BodyKind): Extension {
  return linter((view): Diagnostic[] => {
    if (kind() !== 'json') return []
    const text = view.state.doc.toString()
    const problem = jsonProblem(text)
    if (!problem) return []
    const from = Math.min(problem.from, Math.max(0, text.length - 1))
    return [{ from, to: Math.min(text.length, from + 1), severity: 'error', message: problem.message }]
  }, { delay: 300 })
}

const searchKeys = searchKeymap.filter((binding) => binding.key !== 'Mod-g' && binding.key !== 'Mod-Alt-g')

async function languageFor(kind: BodyKind): Promise<Extension | null> {
  if (kind === 'graphql') return graphqlLanguage
  if (kind === 'text') return null
  const { loadLanguage } = await import('../files/languages')
  return loadLanguage(`body.${extensionOf(kind)}`)
}

export function codeEditor(options: CodeEditorOptions): CodeEditor {
  const el = h('div', { class: 'hx-cm', dir: 'ltr', role: 'group', 'aria-label': options.label })
  let kind = options.kind
  let pending = options.text
  let view: EditorView | null = null
  let destroyed = false
  const language = new Compartment()
  const theme = new Compartment()
  const applyKind = (next: BodyKind): void => {
    void languageFor(next).then((extension) => { if (!destroyed && view && kind === next) view.dispatch({ effects: language.reconfigure(extension ?? []) }) })
  }

  const entry: Live = { el, mounted: () => view !== null, destroy: () => api.destroy() }
  for (const other of [...live]) if (other.mounted() && !other.el.isConnected) other.destroy()
  live.add(entry)

  const retheme = (): void => {
    if (!view) return
    void import('../files/cmTheme').then((module) => { if (!destroyed && view) view.dispatch({ effects: theme.reconfigure(module.baseTheme(!isLight())) }) })
  }

  void import('../files/cmTheme').then((module) => {
    if (destroyed) return
    const readOnly = options.readOnly === true
    const extensions: Extension[] = [
      lineNumbers(), foldGutter(), codeFolding(), history(), drawSelection(), highlightActiveLine(), highlightActiveLineGutter(), bracketMatching(), highlightSelectionMatches(), indentOnInput(), indentUnit.of('  '),
      keymap.of([{ key: 'Shift-Alt-f', run: () => { api.format(); return true } }, ...defaultKeymap, ...historyKeymap, ...searchKeys, ...foldKeymap, indentWithTab]),
      theme.of(module.baseTheme(!isLight())), quiet, language.of([]),
      EditorState.readOnly.of(readOnly), EditorView.editable.of(true), EditorView.contentAttributes.of({ 'aria-label': options.label }),
      options.wrap ? EditorView.lineWrapping : [],
      options.placeholder ? placeholder(options.placeholder) : [],
      options.variables ? [variableHighlight(options.variables.defined), variableHover(options.variables)] : [],
      options.lintJson ? jsonLint(() => kind) : [],
      EditorView.updateListener.of((update) => {
        if (!update.docChanged) return
        pending = update.state.doc.toString()
        options.onChange?.(pending)
      })
    ]
    view = new EditorView({ parent: el, state: EditorState.create({ doc: pending, extensions }) })
    applyKind(kind)
  })

  themeListeners.add(retheme)
  watchTheme()

  const api: CodeEditor = {
    el,
    text: () => (view ? view.state.doc.toString() : pending),
    setText(text) {
      pending = text
      if (view && view.state.doc.toString() !== text) view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } })
    },
    setKind(next) {
      kind = next
      applyKind(next)
    },
    format() {
      const pretty = formatBody(api.text(), kind)
      if (pretty === null || pretty === api.text()) return false
      api.setText(pretty)
      return true
    },
    search(query) {
      if (!view) return
      view.dispatch({ effects: setSearchQuery.of(new SearchQuery({ search: query, caseSensitive: false })) })
      if (query !== '') findNext(view)
    },
    focus: () => view?.focus(),
    scrollToStart() {
      view?.dispatch({ selection: { anchor: 0 }, effects: EditorView.scrollIntoView(0, { y: 'start' }) })
    },
    destroy() {
      if (destroyed) return
      destroyed = true
      themeListeners.delete(retheme)
      live.delete(entry)
      view?.destroy()
      view = null
    }
  }
  return api
}

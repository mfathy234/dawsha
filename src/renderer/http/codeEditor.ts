import { Compartment, EditorState, type Extension } from '@codemirror/state'
import { Decoration, EditorView, MatchDecorator, ViewPlugin, drawSelection, highlightActiveLine, highlightActiveLineGutter, hoverTooltip, keymap, lineNumbers, placeholder, type DecorationSet, type Tooltip, type ViewUpdate } from '@codemirror/view'
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands'
import { bracketMatching, codeFolding, foldGutter, foldKeymap, indentOnInput, indentUnit } from '@codemirror/language'
import { SearchQuery, findNext, highlightSelectionMatches, searchKeymap, setSearchQuery } from '@codemirror/search'
import { linter, type Diagnostic } from '@codemirror/lint'
import type { VariableInfo } from '../../shared/http/types'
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
  /** Turns on {{variable}} highlighting and the hover; resolves one name in main. */
  resolveVariable?: (name: string) => Promise<VariableInfo | null>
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
  '.cm-tooltip.hx-vartip': { border: 'none', borderRadius: '8px', backgroundColor: 'var(--surface)', color: 'var(--text)', boxShadow: '0 6px 24px rgb(0 0 0 / .28)', padding: '6px 10px', fontSize: '12px', maxWidth: '360px' },
  '.hx-vartip .hx-vt-name': { fontFamily: 'var(--font-mono)', color: 'var(--hx-green, var(--accent))' },
  '.hx-vartip .hx-vt-value': { fontFamily: 'var(--font-mono)', wordBreak: 'break-all', userSelect: 'text' },
  '.hx-vartip .hx-vt-note': { color: 'var(--text-3)', marginTop: '2px' }
})

function variableHighlight(): Extension {
  const matcher = new MatchDecorator({ regexp: /\{\{\s*[^{}\s][^{}\n]*?\s*\}\}/g, decoration: Decoration.mark({ class: 'cm-hx-var' }) })
  return ViewPlugin.fromClass(class {
    decorations: DecorationSet
    constructor(view: EditorView) { this.decorations = matcher.createDeco(view) }
    update(update: ViewUpdate): void { this.decorations = matcher.updateDeco(update, this.decorations) }
  }, { decorations: (plugin) => plugin.decorations })
}

const SOURCE_LABEL: Record<VariableInfo['source'], string> = { environment: 'from the environment', collection: 'from the collection', globals: 'from globals', 'built-in': 'built in, a new value on every send', unset: 'not defined in this environment' }

function variableHover(resolve: (name: string) => Promise<VariableInfo | null>): Extension {
  return hoverTooltip(async (view, pos): Promise<Tooltip | null> => {
    const line = view.state.doc.lineAt(pos)
    const token = variableAt(line.text, pos - line.from)
    if (!token) return null
    const info = await resolve(token.name).catch(() => null)
    return {
      pos: line.from + token.from,
      end: line.from + token.to,
      above: true,
      create: () => ({
        dom: h('div', { class: 'hx-vartip', dir: 'ltr' },
          h('div', { class: 'hx-vt-name' }, token.name),
          info === null ? h('div', { class: 'hx-vt-note' }, 'Could not be resolved') : info.secret ? h('div', { class: 'hx-vt-value' }, '•••• (secret, hidden)') : info.value !== null ? h('div', { class: 'hx-vt-value' }, info.value === '' ? '(empty)' : info.value) : null,
          info === null ? null : h('div', { class: 'hx-vt-note' }, SOURCE_LABEL[info.source]))
      })
    }
  }, { hideOnChange: true, hoverTime: 350 })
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
    void import('../files/editor').then((module) => { if (!destroyed && view) view.dispatch({ effects: theme.reconfigure(module.baseTheme(!isLight())) }) })
  }

  void import('../files/editor').then((module) => {
    if (destroyed) return
    const readOnly = options.readOnly === true
    const extensions: Extension[] = [
      lineNumbers(), foldGutter(), codeFolding(), history(), drawSelection(), highlightActiveLine(), highlightActiveLineGutter(), bracketMatching(), highlightSelectionMatches(), indentOnInput(), indentUnit.of('  '),
      keymap.of([{ key: 'Shift-Alt-f', run: () => { api.format(); return true } }, ...defaultKeymap, ...historyKeymap, ...searchKeys, ...foldKeymap, indentWithTab]),
      theme.of(module.baseTheme(!isLight())), quiet, language.of([]),
      EditorState.readOnly.of(readOnly), EditorView.editable.of(true), EditorView.contentAttributes.of({ 'aria-label': options.label }),
      options.wrap ? EditorView.lineWrapping : [],
      options.placeholder ? placeholder(options.placeholder) : [],
      options.resolveVariable ? [variableHighlight(), variableHover(options.resolveVariable)] : [],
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

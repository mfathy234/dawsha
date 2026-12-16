import type { Extension } from '@codemirror/state'
import { h } from '../dom'

export interface SqlEditor {
  el: HTMLElement
  text(): string
  /** The selected text, or '' when nothing is selected. */
  selection(): string
  cursor(): number
  setText(text: string): void
  focus(): void
  destroy(): void
}

/** The Files editor's CodeMirror theme with SQL highlighting. The libraries load when the SQL tab first opens, not at app start. */
export function sqlEditor(options: { text: string; label: string; onRun: () => void; onChange?: (text: string) => void }): SqlEditor {
  const el = h('div', { class: 'svc-sql-editor', dir: 'ltr', role: 'group', 'aria-label': options.label })
  let pending = options.text
  let view: import('@codemirror/view').EditorView | null = null
  let destroyed = false

  void (async () => {
    const [state, cmView, commands, language, files, languages] = await Promise.all([
      import('@codemirror/state'), import('@codemirror/view'), import('@codemirror/commands'), import('@codemirror/language'),
      import('../files/cmTheme'), import('../files/languages')
    ])
    const sql: Extension | null = await languages.loadLanguage('query.sql')
    if (destroyed) return
    const dark = document.documentElement.dataset.kind !== 'light'
    view = new cmView.EditorView({
      parent: el,
      state: state.EditorState.create({
        doc: pending,
        extensions: [
          cmView.lineNumbers(), commands.history(), cmView.drawSelection(), cmView.highlightActiveLine(), language.bracketMatching(), language.indentUnit.of('  '),
          cmView.keymap.of([{ key: 'Mod-Enter', run: () => { options.onRun(); return true } }, ...commands.defaultKeymap, ...commands.historyKeymap, commands.indentWithTab]),
          files.baseTheme(dark), cmView.EditorView.lineWrapping, sql ?? [],
          cmView.EditorView.contentAttributes.of({ 'aria-label': options.label }),
          cmView.EditorView.updateListener.of((update) => {
            if (!update.docChanged) return
            pending = update.state.doc.toString()
            options.onChange?.(pending)
          })
        ]
      })
    })
  })()

  return {
    el,
    text: () => view?.state.doc.toString() ?? pending,
    cursor: () => view?.state.selection.main.head ?? 0,
    selection: () => view ? view.state.selection.ranges.map((r) => view!.state.sliceDoc(r.from, r.to)).join('\n').trim() : '',
    setText(text) {
      pending = text
      view?.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } })
    },
    focus: () => view?.focus(),
    destroy() { destroyed = true; view?.destroy(); view = null }
  }
}

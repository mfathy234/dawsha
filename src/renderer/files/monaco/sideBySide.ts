import type * as Api from '../../../../node_modules/monaco-editor/esm/vs/editor/editor.api.js'
import { CODE_FONT } from '../cmTheme'
import type { SideBySideOptions } from '../editorApi'
import { editorOptionsFor } from './options'
import { themeName } from './theme'

/** The file next to the version on main in Monaco's own two-pane diff, read only: stage, revert and comments live in the one-column view. */
export class MonacoSideBySide {
  private readonly diff: Api.editor.IStandaloneDiffEditor
  private readonly original: Api.editor.ITextModel
  private readonly modified: Api.editor.ITextModel
  private readonly root = document.createElement('div')

  constructor(monaco: typeof Api, host: HTMLElement, options: SideBySideOptions) {
    this.root.className = 'monaco-side-by-side side-by-side'
    host.append(this.root)
    const size = Number.parseFloat(getComputedStyle(host).getPropertyValue('--editor-font-size')) || 13
    const look = editorOptionsFor({ plain: false, wrap: false, fontSize: size, readOnly: true, theme: themeName(options.theme), font: CODE_FONT })
    this.diff = monaco.editor.createDiffEditor(this.root, {
      ...look,
      renderSideBySide: true,
      useInlineViewWhenSpaceIsLimited: false,
      originalEditable: false,
      readOnly: true,
      ignoreTrimWhitespace: false,
      renderOverviewRuler: false,
      diffAlgorithm: 'legacy',
      maxComputationTime: 0,
      hideUnchangedRegions: { enabled: true, minimumLineCount: 6, contextLineCount: 3, revealLineCount: 20 }
    })
    const uri = monaco.Uri.from({ scheme: 'dawsha-side', authority: String(Math.random()).slice(2), path: `/${options.path}` })
    this.modified = monaco.editor.createModel(options.text.replace(/\r\n?/g, '\n'), undefined, uri)
    this.original = monaco.editor.createModel(options.base.replace(/\r\n?/g, '\n'), this.modified.getLanguageId())
    this.diff.setModel({ original: this.original, modified: this.modified })
  }

  get el(): HTMLElement {
    return this.root
  }

  destroy(): void {
    this.diff.dispose()
    this.original.dispose()
    this.modified.dispose()
    this.root.remove()
  }
}

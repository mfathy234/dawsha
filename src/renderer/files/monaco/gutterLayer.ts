import type * as Monaco from '../../../../node_modules/monaco-editor/esm/vs/editor/editor.api.js'

type Editor = Monaco.editor.ICodeEditor

/** One narrow column of marks in the gutter. `marker` is asked only for lines on screen. */
export interface GutterColumn {
  name: string
  width: number
  marker(line: number): HTMLElement | null
}

/**
 * The review, blame, touch and change marks sit in their own columns beside the line numbers. Monaco's glyph margin can only draw
 * CSS classes, and these are buttons with logos, so this layer places real elements for the visible lines and redraws as they scroll.
 */
export class GutterLayer {
  private readonly root = document.createElement('div')
  private columns: readonly GutterColumn[] = []
  private frame = 0
  private readonly subscriptions: Monaco.IDisposable[]

  constructor(private readonly editor: Editor, private readonly lineHeight: () => number) {
    this.root.className = 'monaco-mark-layer'
    this.subscriptions = [
      editor.onDidScrollChange(() => this.schedule()),
      editor.onDidLayoutChange(() => this.schedule()),
      editor.onDidContentSizeChange(() => this.schedule()),
      editor.onDidChangeModelContent(() => this.schedule()),
      editor.onDidChangeHiddenAreas(() => this.schedule())
    ]
    editor.getDomNode()?.querySelector('.overflow-guard')?.append(this.root)
  }

  /** Replaces the columns. An empty list removes the layer and gives its width back. */
  setColumns(columns: readonly GutterColumn[]): void {
    this.columns = columns
    const total = columns.reduce((sum, column) => sum + column.width, 0)
    this.editor.updateOptions({ lineDecorationsWidth: total > 0 ? total + 14 : 10 })
    this.root.hidden = columns.length === 0
    this.schedule()
  }

  /** Draws again soon: after the data behind a column changed. */
  refresh(): void {
    this.schedule()
  }

  private schedule(): void {
    if (this.frame !== 0 || this.columns.length === 0) return
    this.frame = requestAnimationFrame(() => {
      this.frame = 0
      this.draw()
    })
  }

  private draw(): void {
    if (this.columns.length === 0) {
      this.root.replaceChildren()
      return
    }
    const info = this.editor.getLayoutInfo()
    const lineHeight = this.lineHeight()
    const scrollTop = this.editor.getScrollTop()
    this.root.style.left = `${info.decorationsLeft}px`
    const fragment = document.createDocumentFragment()
    for (const range of this.editor.getVisibleRanges()) {
      for (let line = range.startLineNumber; line <= range.endLineNumber; line += 1) {
        let left = 0
        for (const column of this.columns) {
          const marker = column.marker(line)
          if (marker) {
            marker.style.position = 'absolute'
            marker.style.left = `${left}px`
            marker.style.top = `${this.editor.getTopForLineNumber(line) - scrollTop}px`
            marker.style.width = `${column.width}px`
            marker.style.height = `${lineHeight}px`
            marker.dataset.line = String(line)
            fragment.append(marker)
          }
          left += column.width
        }
      }
    }
    this.root.replaceChildren(fragment)
  }

  dispose(): void {
    cancelAnimationFrame(this.frame)
    for (const subscription of this.subscriptions) subscription.dispose()
    this.root.remove()
  }
}

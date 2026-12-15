import type * as Api from '../../../../node_modules/monaco-editor/esm/vs/editor/editor.api.js'
import { addMarkEl, blameMarkEl, commentBoxEl, hunkButtonEl, touchMarkEl } from '../annotationDom'
import { buildHunks, textLines, type Hunk } from '../changeHunks'
import type { DraftComment, EditorAnnotations } from '../editorApi'
import { GutterLayer, type GutterColumn } from './gutterLayer'
import { addedLinesOf, changeStartLines, toLineChanges, type MonacoLineChange } from './lineChanges'
import { addZone } from './zones'
import type { LineEndings } from './eol'

type ICodeEditor = Api.editor.ICodeEditor

export interface InlineChangesInit {
  model: Api.editor.ITextModel
  codeHost: HTMLElement
  host: HTMLElement
  baseText: string
  options(): Api.editor.IEditorConstructionOptions
  onWire(editor: ICodeEditor): void
  getEndings(): LineEndings
  notify(): void
}

interface Found {
  changes: readonly MonacoLineChange[]
  added: ReadonlySet<number>
  hunks: readonly Hunk[]
  byLine: ReadonlyMap<number, Hunk>
}

const MARK_WIDTH = 22
const COMMENT_HEIGHT = 84

const NONE: Found = { changes: [], added: new Set(), hunks: [], byLine: new Map() }

/**
 * The Changes view on Monaco: its diff editor in inline mode over the file's own model, so edits stay in the one buffer.
 * Review comments, blame, the change buttons and the touch marks are drawn on the modified side from the diff's line changes.
 */
export class InlineChanges {
  readonly modified: ICodeEditor
  private readonly diff: Api.editor.IStandaloneDiffEditor
  private readonly base: Api.editor.ITextModel
  private readonly diffHost = document.createElement('div')
  private readonly layer: GutterLayer
  private readonly subscriptions: Api.IDisposable[] = []
  private spec: EditorAnnotations | null = null
  private zones = new Map<string, { key: string; remove: () => void }>()
  private found: Found = NONE
  private foundFor = -1
  private revision = 0

  constructor(private readonly monaco: typeof Api, private readonly init: InlineChangesInit) {
    this.diffHost.className = 'monaco-diff-host'
    init.host.append(this.diffHost)
    this.base = monaco.editor.createModel(init.baseText.includes('\r') ? init.baseText.replace(/\r\n?/g, '\n') : init.baseText, init.model.getLanguageId())
    this.diff = monaco.editor.createDiffEditor(this.diffHost, {
      ...init.options(),
      renderSideBySide: false,
      originalEditable: false,
      enableSplitViewResizing: false,
      ignoreTrimWhitespace: false,
      renderOverviewRuler: false,
      renderIndicators: true,
      renderMarginRevertIcon: false,
      diffAlgorithm: 'legacy',
      maxComputationTime: 0,
      hideUnchangedRegions: { enabled: false },
      useInlineViewWhenSpaceIsLimited: false
    })
    this.diff.setModel({ original: this.base, modified: init.model })
    this.modified = this.diff.getModifiedEditor()
    this.layer = new GutterLayer(this.modified, () => this.modified.getOption(monaco.editor.EditorOption.lineHeight))
    init.onWire(this.modified)
    this.subscriptions.push(this.diff.onDidUpdateDiff(() => this.updated()))
    this.updated()
  }

  updateOptions(options: Api.editor.IEditorOptions): void {
    this.diff.updateOptions(options)
    this.modified.updateOptions(options)
  }

  /** The diff worker has answered at least once, so the change lines are known. */
  ready(): boolean {
    return this.diff.getLineChanges() !== null
  }

  version(): number {
    return this.revision
  }

  private updated(): void {
    this.foundFor = -1
    this.revision += 1
    this.render()
    this.init.notify()
  }

  private current(): Found {
    const changes = this.diff.getLineChanges()
    if (!changes) return NONE
    const key = this.revision * 1_000_000 + this.init.model.getVersionId()
    if (this.foundFor === key) return this.found
    const lineChanges = toLineChanges(changes)
    const before = textLines(this.base.getValue(), '\n')
    const after = textLines(this.init.model.getValue(), '\n')
    const comparable = before.lines.length === 0 ? after.finalNewline : before.finalNewline === after.finalNewline
    const hunks = comparable ? buildHunks(before.lines, after.lines, lineChanges, '\n') : []
    const byLine = new Map<number, Hunk>()
    for (const hunk of hunks) for (const change of hunk.changes) byLine.set(Math.min(change.curStart + 1, this.init.model.getLineCount()), hunk)
    this.found = { changes, added: new Set(addedLinesOf(changes)), hunks, byLine }
    this.foundFor = key
    return this.found
  }

  addedLines(): number[] {
    return [...this.current().added]
  }

  /** The first line of each change in the current text, in order. */
  startLines(): number[] {
    return changeStartLines(this.current().changes, this.init.model.getLineCount())
  }

  annotate(spec: EditorAnnotations): void {
    this.spec = spec
    this.render()
  }

  private render(): void {
    const spec = this.spec
    if (!spec) return
    const found = this.current()
    const columns: GutterColumn[] = []
    const { touches, hunks, review } = spec
    if (touches && touches.lines.size > 0) {
      columns.push({
        name: 'touch', width: MARK_WIDTH, sparse: () => touches.lines.keys(),
        marker: (line) => {
          const touch = touches.lines.get(line)
          if (!touch) return null
          const mark = touchMarkEl(touch)
          mark.addEventListener('click', () => touches.open(touch))
          return mark
        }
      })
    }
    if (hunks) {
      columns.push({
        name: 'hunk', width: MARK_WIDTH, sparse: () => found.byLine.keys(),
        marker: (line) => {
          const hunk = found.byLine.get(line)
          if (!hunk) return null
          const button = hunkButtonEl(hunk)
          button.addEventListener('click', () => hunks.open(hunk, button.getBoundingClientRect()))
          return button
        }
      })
    }
    if (review) {
      columns.push({
        name: 'blame', width: MARK_WIDTH,
        marker: (line) => {
          const blame = review.blame.get(line)
          return blame && found.added.has(line) ? blameMarkEl(blame) : null
        }
      }, {
        name: 'add', width: MARK_WIDTH,
        marker: (line) => {
          if (!found.added.has(line)) return null
          const mark = addMarkEl(line)
          mark.addEventListener('click', () => this.addComment(review, found, line))
          return mark
        }
      })
    }
    this.layer.setColumns(columns)
    this.syncComments(review?.comments ?? [], review)
  }

  private addComment(review: NonNullable<EditorAnnotations['review']>, found: Found, line: number): void {
    const selection = this.modified.getSelection()
    const first = selection?.startLineNumber ?? line
    const last = selection && !selection.isEmpty() && selection.endColumn === 1 && selection.endLineNumber > selection.startLineNumber ? selection.endLineNumber - 1 : (selection?.endLineNumber ?? line)
    if (selection && !selection.isEmpty() && line >= first && line <= last && last > first) review.onAdd(first, last)
    else review.onAdd(line)
    void found
  }

  private syncComments(comments: readonly DraftComment[], review: EditorAnnotations['review']): void {
    const wanted = new Map<string, DraftComment>()
    for (const comment of comments) if (comment.line >= 1) wanted.set(comment.id, comment)
    for (const [id, zone] of this.zones) {
      const next = wanted.get(id)
      if (!next || zone.key !== commentKey(next)) {
        zone.remove()
        this.zones.delete(id)
      }
    }
    if (!review) return
    const ordered = [...wanted.values()].sort((a, b) => a.line - b.line)
    for (const comment of ordered) {
      if (this.zones.has(comment.id)) continue
      const after = Math.min(comment.endLine ?? comment.line, this.init.model.getLineCount())
      const remove = addZone(this.modified, () => this.init.model.getLineCount(), after, commentBoxEl(comment, review), COMMENT_HEIGHT)
      this.zones.set(comment.id, { key: commentKey(comment), remove })
    }
  }

  dispose(): void {
    for (const subscription of this.subscriptions) subscription.dispose()
    for (const zone of this.zones.values()) zone.remove()
    this.zones.clear()
    this.layer.dispose()
    this.diff.dispose()
    this.base.dispose()
    this.diffHost.remove()
  }
}

const commentKey = (comment: DraftComment): string => `${comment.text}|${comment.editing === true}|${comment.line}|${comment.endLine ?? ''}|${comment.status}`

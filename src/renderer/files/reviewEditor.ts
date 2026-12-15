import { RangeSetBuilder, StateField, type EditorState, type Extension } from '@codemirror/state'
import { getChunks } from '@codemirror/merge'
import { Decoration, EditorView, GutterMarker, WidgetType, gutter, type DecorationSet } from '@codemirror/view'
import type { LineBlame } from '../../shared/fileActivity'
import { addMarkEl, blameMarkEl, commentBoxEl } from './annotationDom'
import type { DraftComment, ReviewAnnotations } from './editorApi'

const addedCache = new WeakMap<object, ReadonlySet<number>>()

const NONE: ReadonlySet<number> = new Set()

function addedSet(state: EditorState): ReadonlySet<number> {
  const chunks = getChunks(state)
  if (!chunks) return NONE
  const known = addedCache.get(chunks)
  if (known) return known
  const set = new Set(addedLinesOf(state))
  addedCache.set(chunks, set)
  return set
}

class AddMarker extends GutterMarker {
  constructor(private readonly line: number) {
    super()
  }

  override eq(other: AddMarker): boolean {
    return other.line === this.line
  }

  override toDOM(): HTMLElement {
    return addMarkEl(this.line)
  }
}

class BlameMarker extends GutterMarker {
  constructor(private readonly blame: LineBlame) {
    super()
  }

  override eq(other: BlameMarker): boolean {
    return other.blame.key === this.blame.key && other.blame.at === this.blame.at && other.blame.task === this.blame.task && other.blame.exact === this.blame.exact
  }

  override toDOM(): HTMLElement {
    return blameMarkEl(this.blame)
  }
}

class CommentWidget extends WidgetType {
  constructor(private readonly comment: DraftComment, private readonly hooks: ReviewAnnotations) {
    super()
  }

  override eq(other: CommentWidget): boolean {
    return other.comment.id === this.comment.id && other.comment.text === this.comment.text && other.comment.editing === this.comment.editing && other.comment.line === this.comment.line && other.comment.endLine === this.comment.endLine && other.comment.status === this.comment.status
  }

  override ignoreEvent(): boolean {
    return true
  }

  override toDOM(): HTMLElement {
    return commentBoxEl(this.comment, this.hooks)
  }
}

function widgets(state: EditorState, hooks: ReviewAnnotations): DecorationSet {
  const builder = new RangeSetBuilder<Decoration>()
  const ordered = [...hooks.comments].filter((comment) => comment.line >= 1).sort((a, b) => a.line - b.line)
  for (const comment of ordered) {
    const line = state.doc.line(Math.min(comment.endLine ?? comment.line, state.doc.lines))
    builder.add(line.to, line.to, Decoration.widget({ widget: new CommentWidget(comment, hooks), block: true, side: 1 }))
  }
  return builder.finish()
}

/** The Changes view's extras: a + on every added line, a mark for who wrote it, and the comments under their lines. */
export function reviewExtension(hooks: ReviewAnnotations): Extension {
  const lineNumber = (state: EditorState, from: number): number => state.doc.lineAt(from).number
  const field = StateField.define<DecorationSet>({
    create: (state) => widgets(state, hooks),
    update: (value, tr) => (tr.docChanged ? widgets(tr.state, hooks) : value),
    provide: (f) => EditorView.decorations.from(f)
  })
  const add = gutter({
    class: 'cm-review-gutter',
    lineMarker: (view, line) => (addedSet(view.state).has(lineNumber(view.state, line.from)) ? new AddMarker(lineNumber(view.state, line.from)) : null),
    lineMarkerChange: () => true,
    domEventHandlers: {
      click(view, line) {
        const number = lineNumber(view.state, line.from)
        if (!addedSet(view.state).has(number)) return false
        const { from, to } = view.state.selection.main
        const first = lineNumber(view.state, from)
        const last = lineNumber(view.state, to)
        if (to > from && number >= first && number <= last && last > first) hooks.onAdd(first, last)
        else hooks.onAdd(number)
        return true
      }
    }
  })
  const blame = gutter({
    class: 'cm-blame-gutter',
    lineMarker: (view, line) => {
      const number = lineNumber(view.state, line.from)
      const found = hooks.blame.get(number)
      return found && addedSet(view.state).has(number) ? new BlameMarker(found) : null
    },
    lineMarkerChange: () => true
  })
  return [field, blame, add]
}

/** The lines the unified merge view marks as added: the new side of every chunk that has text. */
export function addedLinesOf(state: EditorState): number[] {
  const chunks = getChunks(state)?.chunks ?? []
  const lines: number[] = []
  for (const chunk of chunks) {
    if (chunk.toB <= chunk.fromB) continue
    const first = state.doc.lineAt(chunk.fromB).number
    const last = state.doc.lineAt(Math.max(chunk.fromB, chunk.toB - 1)).number
    for (let line = first; line <= last; line += 1) lines.push(line)
  }
  return lines
}

import type { AgentFileTouch } from '../../shared/codeNavExtras'
import type { LineBlame } from '../../shared/fileActivity'
import type { ReviewDraft } from '../../shared/reviewDrafts'
import type { Hunk } from './changeHunks'
import type { IndentSettings } from './indentRules'
import type { ProblemMark } from './problemMarks'

export type EditorTheme = 'dark' | 'light'

export interface EditorOptions {
  text: string
  path: string
  /** The checkout the file belongs to; the editor names its model after the real file so the language host can find it. */
  folder?: string
  /** The file's path from `folder`, which differs from `path` when the project sits below the repository root. */
  projectPath?: string
  readOnly: boolean
  theme: EditorTheme
  /** Wrap long lines instead of scrolling sideways. */
  wrap?: boolean
}

export interface CursorInfo {
  line: number
  col: number
  startLine: number
  endLine: number
  selected: number
}

/** A place in the buffer, both counted from 1. */
export interface EditorPosition {
  line: number
  column: number
}

/** The selection as buffer offsets; `head` is the end the caret is on. */
export interface EditorSelection {
  anchor: number
  head: number
}

export interface OutlineItem {
  name: string
  kind: 'class' | 'function' | 'heading' | 'type' | 'const'
  from: number
  line: number
  depth: number
}

export interface Identifier {
  name: string
  from: number
  to: number
}

export interface HoverTip {
  display: string
  documentation: string
  /** Found by a text search, not a language service. */
  byName: boolean
}

export type HoverProvider = (pos: number) => Promise<HoverTip | null>

/** What a block builds; `dispose` runs when it is removed from the editor. */
export type InlineElement = HTMLElement & { dispose?: () => void }

/** A block of UI under one line of code: the peek or a short message. `build` gets the width the card may use. */
export interface InlineSpec {
  id: number
  line: number
  build(width: number): InlineElement
}

export interface DraftComment extends ReviewDraft {
  /** The comment is open in a text box: new, or being edited. */
  editing?: boolean
}

/** The Changes view's review extras: a + on every added line, who wrote it, and the comments under their lines. */
export interface ReviewAnnotations {
  comments: readonly DraftComment[]
  blame: ReadonlyMap<number, LineBlame>
  onAdd(line: number, endLine?: number): void
  onEdit(id: string): void
  onSave(id: string, text: string): void
  onCancel(id: string): void
  onDelete(id: string): void
}

/** The Changes view's decorations by kind. Null leaves a kind out. */
export interface EditorAnnotations {
  review: ReviewAnnotations | null
  /** Which agent session changed each line, by 1-based line. */
  touches: { lines: ReadonlyMap<number, AgentFileTouch>; open(touch: AgentFileTouch): void } | null
  /** A button on the first line of every change; it was pressed with the change and the button's box. */
  hunks: { open(hunk: Hunk, anchor: DOMRect): void } | null
}

export const NO_ANNOTATIONS: EditorAnnotations = { review: null, touches: null, hunks: null }

export type DecorationKind =
  | 'breakpoint' | 'breakpoint-disabled' | 'breakpoint-condition' | 'logpoint'
  | 'current-line' | 'inline-value'
  | 'coverage-hit' | 'coverage-partial' | 'coverage-miss'
  | 'test-run' | 'test-pass' | 'test-fail'
  | 'run-entry'
  | 'diagnostic-error' | 'diagnostic-warning' | 'diagnostic-info'

export interface EditorDecoration {
  /** 1-based. */
  line: number
  column?: number
  endLine?: number
  endColumn?: number
  kind: DecorationKind
  /** Markdown shown on hover. */
  hover?: string
  /** Text drawn after the line, such as an inline value. */
  after?: string
}

/** What the Files tab needs from a code editor. Nothing here names an editor library. */
export interface FileEditor {
  setText(text: string): void
  /** The buffer as it is saved: with the file's own line endings. */
  getText(): string
  /** The buffer differs from the text last marked saved. Cheap: it compares versions, not text. */
  isModified(): boolean
  /** The buffer is now what is on disk: loaded, saved or reloaded. */
  markSaved(): void
  /** Remembers the buffer as it is now; the returned function marks that version saved, even if the user typed meanwhile. */
  savePoint(): () => void
  /** The buffer is compared with this text from now on, not with an earlier version: after a merge the disk holds `text`, whatever undo walks back to. */
  rebaseSaved(text: string): void
  /** The buffer with `\n` line endings, for offsets and line lookups. */
  docText(): string
  setReadOnly(readOnly: boolean): void
  setTheme(theme: EditorTheme): void
  /** Wraps long lines, or lets them run on. Also re-measures: the font size is set on the host and changes line heights. */
  setWrap(wrap: boolean): void
  showChanges(baseText: string | null): void
  showFile(): void
  annotate(annotations: EditorAnnotations): void
  /** Line numbers (1-based) the Changes view shows as added. */
  addedLines(): number[]
  /** Changes whenever the Changes view's list of changes does, so a caller can tell the lines it drew are stale. */
  changesVersion(): number
  /** The list of changes was computed or recomputed (an editor that computes it away from the page reports it late). */
  onChanges(cb: () => void): void
  /** The line, 1-based, that a document position is on. */
  lineAt(pos: number): number
  lineCount(): number
  /** The text of a 1-based line, without its line ending. */
  lineText(line: number): string
  /** The buffer's length in offsets. */
  length(): number
  positionAt(offset: number): EditorPosition
  /** The document position of a 1-based line and column, clamped into the file. */
  posAt(line: number, column: number): number
  onDirty(cb: () => void): void
  onCursor(cb: (info: CursorInfo) => void): void
  onLanguage(cb: () => void): void
  cursor(): CursorInfo
  /** The caret's document position. */
  cursorPos(): number
  selection(): EditorSelection
  /** Moves the caret, or selects from the anchor to the head. Does not scroll. */
  setSelection(anchor: number, head?: number): void
  /** The selected text, or an empty string. */
  selectedText(): string
  outline(): OutlineItem[]
  /** Puts the caret at a position and scrolls it to the top of the editor. */
  reveal(pos: number): void
  /** Scrolls a range into view, centred, without moving the caret. */
  revealRange(from: number, to: number): void
  /** Puts the caret at a position, scrolls it into view (centred) and focuses the editor. */
  jumpTo(pos: number, options?: { focus?: boolean }): void
  focus(): void
  /** Shows or hides the editor without destroying it. */
  setVisible(visible: boolean): void
  /** The editor's box on screen. */
  clientRect(): DOMRect
  /** True when a key pressed on this element would type into the buffer. */
  isTypingTarget(target: Element): boolean
  destroy(): void
  /** The name at a document position, or null in comments, strings and blank spots. */
  identifierAt(pos: number): Identifier | null
  /** Shows a block under a line: the peek or a short message. Replaces what was shown before. */
  showInline(line: number, build: InlineSpec['build']): void
  clearInline(): void
  /** The line, 1-based, that the inline block sits under. */
  inlineLine(): number | null
  flash(line: number): void
  setProblems(marks: readonly ProblemMark[]): void
  setIndent(settings: IndentSettings | null): void
  /** Ctrl+click (Cmd+click) on a name. */
  onGoto(cb: (pos: number) => void): void
  /** What resting the pointer on a name shows; null turns hover off. */
  setHover(provider: HoverProvider | null): void
  /** Moves to the next (1) or previous (-1) change in the Changes view. False when there is none that way. `fromEdge` starts from the file's start (or end) instead of the caret. */
  stepChange(direction: 1 | -1, fromEdge?: boolean): boolean
  /** Moves to the next or previous problem underline. False when the file has none. */
  stepProblem(direction: 1 | -1): boolean
  /** One layer per feature; the layer's decorations are replaced as a whole. An empty list clears the layer. */
  setDecorations(layer: string, items: readonly EditorDecoration[]): void
  /** A click in the gutter, with the decoration kind that was under it (null for none). Returns the unsubscribe. */
  onGutterClick(cb: (line: number, decoration: DecorationKind | null, event: MouseEvent) => void): () => void
  /** Puts a block of UI under a line (a failure, a comment). Several can be open at once. Returns the remover. */
  addZone(afterLine: number, element: HTMLElement, heightPx?: number): () => void
  /** Scrolls a 1-based line into view without moving the caret. */
  revealLine(line: number, mode?: 'center' | 'top'): void
}

export type EditorFactory = (host: HTMLElement, options: EditorOptions) => FileEditor

export interface SideBySideOptions {
  base: string
  text: string
  path: string
  theme: EditorTheme
}

/** The file next to the version on main, in two panes. */
export interface SideBySideView {
  readonly el: HTMLElement
  destroy(): void
}

export type SideBySideFactory = new (host: HTMLElement, options: SideBySideOptions) => SideBySideView

export interface EditorModule {
  createEditor: EditorFactory
  /** Loads the two-pane view on first use. */
  loadSideBySide(): Promise<SideBySideFactory>
}

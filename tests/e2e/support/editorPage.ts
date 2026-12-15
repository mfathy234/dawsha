import type { Locator, Page } from '@playwright/test'

/**
 * The only e2e file that knows which code editor the app uses. Specs ask for editor concepts
 * (content, tokens, gutter markers, review comments...) and never write an editor class themselves,
 * so replacing the editor means changing this file alone.
 */
export type FilesEditorEngine = 'monaco' | 'codemirror'

/** The engine this run uses: FILES_EDITOR picks one, otherwise the app's default. */
export const FILES_EDITOR: FilesEditorEngine = process.env.FILES_EDITOR === 'codemirror' ? 'codemirror' : 'monaco'

const SELECTORS = {
  codemirror: {
    content: '.cm-content', surface: '.cm-editor', scroller: '.cm-scroller', lines: '.cm-line', tokenLines: '.cm-line span', tokenLine: '.cm-line',
    gutter: '.cm-gutterElement', changedLines: '.cm-changedLine', selection: '.cm-selectionBackground', sticky: '.cm-sticky-row',
    sideBySide: '.cm-mergeView.side-by-side', sidePanes: '.cm-editor', hover: '.cm-hover-tip', problemText: '.cm-problem-text', underline: '.cm-lintRange-error'
  },
  monaco: {
    content: '.monaco-editor:not(.gutter):not(.monaco-diff-editor):not(.original-in-monaco-diff-editor) .lines-content > .view-lines:visible', surface: '.monaco-editor', scroller: '.monaco-editor .monaco-scrollable-element', lines: '.view-line', tokenLines: '.view-line span span',
    tokenLine: '.view-line', gutter: '.line-numbers', changedLines: '.line-insert', selection: '.selected-text', sticky: '.sticky-line-content',
    sideBySide: '.monaco-side-by-side', sidePanes: '.monaco-editor.original-in-monaco-diff-editor, .monaco-editor.modified-in-monaco-diff-editor', hover: '.monaco-hover:not(.hidden)', problemText: '.cm-deco-layer-problem-text', underline: '.squiggly-error'
  }
} as const

export class EditorPage {
  readonly page: Page
  readonly root: Locator
  private readonly engine: FilesEditorEngine
  private readonly css: (typeof SELECTORS)[FilesEditorEngine]

  constructor(page: Page, root: Locator, engine: FilesEditorEngine = FILES_EDITOR) {
    this.page = page
    this.root = root
    this.css = SELECTORS[engine]
    this.engine = engine
  }

  /** The focusable, typeable text surface; click it to focus the editor. */
  get content(): Locator { return this.root.locator(this.css.content).first() }
  /** The element that holds keyboard focus while the editor is focused (Monaco keeps it in a hidden textarea). */
  get focusTarget(): Locator { return this.engine === 'monaco' ? this.root.locator('.monaco-editor .native-edit-context, .monaco-editor textarea.inputarea').first() : this.content }
  /** The whole editor box, for colours and sizes. */
  get surface(): Locator { return this.root.locator(this.css.surface).first() }
  /** The scrolling viewport of the editor. */
  get scroller(): Locator { return this.root.locator(this.css.scroller).first() }
  get lines(): Locator { return this.root.locator(this.css.lines) }

  line(index: number): Locator { return this.lines.nth(index) }
  firstLine(): Locator { return this.lines.first() }

  async text(): Promise<string> { return (await this.content.innerText()).replace(/\u00a0/g, ' ') }
  /** The text of the code lines run together, with the no-break spaces Monaco draws turned back into spaces. */
  async flatText(): Promise<string> { return ((await this.content.textContent()) ?? '').replace(/\u00a0/g, ' ') }
  async lineCount(): Promise<number> { return this.lines.count() }

  async focus(): Promise<void> { await this.content.click() }
  async selectAll(): Promise<void> {
    await this.focus()
    await this.page.keyboard.press('Control+a')
  }
  async type(text: string): Promise<void> { await this.page.keyboard.type(text) }
  async insertText(text: string): Promise<void> { await this.page.keyboard.insertText(text) }
  /** Click the editor, select everything and type over it. */
  async replaceByTyping(text: string): Promise<void> {
    await this.selectAll()
    await this.type(text)
  }
  /** Click the editor, select everything and paste text in one input event. */
  async replaceByInserting(text: string): Promise<void> {
    await this.selectAll()
    await this.insertText(text)
  }
  async waitForReady(): Promise<void> { await this.content.waitFor() }

  /** A highlighted token (a syntax-coloured span). With `inLine` it must sit in a line containing that text. */
  token(name: string, inLine?: string): Locator {
    const exact = new RegExp(`^${name}$`)
    if (inLine === undefined) return this.root.locator(this.css.tokenLines).filter({ hasText: exact }).first()
    return this.root.locator(this.css.tokenLine, { hasText: inLine }).locator('span', { hasText: exact }).first()
  }
  /** The first coloured span whose text contains `text`. */
  tokenContaining(text: string): Locator { return this.root.locator(this.css.tokenLines).filter({ hasText: text }).first() }
  gutterNumber(lineNumber: number): Locator { return this.root.locator(this.css.gutter, { hasText: new RegExp(`^${lineNumber}$`) }) }
  async fontFamily(): Promise<string> { return this.content.evaluate((el) => getComputedStyle(el).fontFamily) }
  /** Scrolls the editor so the top is `top` pixels down (a wheel turn for an editor that owns its scrolling). */
  async scrollTo(top: number): Promise<void> {
    if (this.engine === 'codemirror') {
      await this.scroller.evaluate((node, value) => { node.scrollTop = value }, top)
      return
    }
    await this.focus()
    await this.page.keyboard.press(top > 0 ? 'Control+End' : 'Control+Home')
  }

  /** Highlighted ranges of the current selection (one per cursor or selected range). */
  get selectionRanges(): Locator { return this.root.locator(this.css.selection) }

  /** A decoration of one kind drawn in the gutter or on a line: a breakpoint, the stopped line, a test result. */
  gutterMarker(kind: string): Locator { return this.root.locator(`.cm-deco-${kind}`) }

  /** The gutter's line-number cell for a 1-based line; clicking it is a gutter click. */
  gutterCell(line: number): Locator { return this.root.locator(this.css.gutter).nth(line - 1) }

  get changedLines(): Locator { return this.root.locator(this.css.changedLines) }
  get hunkButtons(): Locator { return this.root.locator('.cm-hunk-btn') }

  get reviewAddButtons(): Locator { return this.root.locator('.cm-review-add') }
  get blameMarks(): Locator { return this.root.locator('.cm-blame-mark') }
  get exactBlameMarks(): Locator { return this.root.locator('.cm-blame-mark:not(.estimated)') }
  get estimatedBlameMarks(): Locator { return this.root.locator('.cm-blame-mark.estimated') }
  get touchMarks(): Locator { return this.root.locator('.cm-touch-mark') }

  get stickyRows(): Locator { return this.root.locator(this.css.sticky) }
  get anyStickyRow(): Locator { return this.page.locator(this.css.sticky) }

  get sideBySide(): Locator { return this.root.locator(this.css.sideBySide) }
  get sideBySidePanes(): Locator { return this.sideBySide.locator(this.css.sidePanes) }

  /** Inline review comment widgets are drawn inside the editor but looked up page-wide, as the specs always did. */
  get reviewInput(): Locator { return this.page.locator('.cm-review-input') }
  get reviewTexts(): Locator { return this.page.locator('.cm-review-text') }
  get reviewComments(): Locator { return this.page.locator('.cm-review-comment') }
  get sentReviewComments(): Locator { return this.page.locator('.cm-review-comment.sent') }

  get hoverTip(): Locator { return this.page.locator(this.css.hover).first() }
  get problemText(): Locator { return this.page.locator(this.css.problemText).first() }
  get problemUnderlines(): Locator { return this.page.locator(this.css.underline) }

  /** The editor drawn inside another surface (for example the peek panel). */
  static within(page: Page, scope: Locator, engine: FilesEditorEngine = FILES_EDITOR): EditorPage { return new EditorPage(page, scope, engine) }
}

/** The Files tab's editor (the visible one). */
export function editorOf(page: Page): EditorPage {
  return new EditorPage(page, page.locator('.files-editor:not([hidden])'))
}

/** The small read-only editor inside the Files peek panel: it is the same editor as the file tabs. */
export function editorIn(page: Page, scope: Locator): EditorPage {
  return EditorPage.within(page, scope)
}

/**
 * The HTTP and SQL editors stay on CodeMirror whatever the Files editor becomes, so they have their own entry point
 * and their own variable-chip helpers.
 */
export class CodeMirrorEditorPage extends EditorPage {
  constructor(page: Page, root: Locator) {
    super(page, root, 'codemirror')
  }

  get variables(): Locator { return this.root.locator('.cm-hx-var') }
  get unsetVariables(): Locator { return this.root.locator('.cm-hx-var.unset') }
}

export function codeMirrorEditor(page: Page, scope: Locator): CodeMirrorEditorPage {
  return new CodeMirrorEditorPage(page, scope)
}

import type { Locator, Page } from '@playwright/test'

/**
 * The only e2e file that knows which code editor the app uses. Specs ask for editor concepts
 * (content, tokens, gutter markers, review comments...) and never write an editor class themselves,
 * so replacing the editor means changing this file alone.
 */
export class EditorPage {
  readonly page: Page
  readonly root: Locator

  constructor(page: Page, root: Locator) {
    this.page = page
    this.root = root
  }

  /** The focusable, typeable text surface; click it to focus the editor. */
  get content(): Locator { return this.root.locator('.cm-content') }
  /** The whole editor box, for colours and sizes. */
  get surface(): Locator { return this.root.locator('.cm-editor') }
  /** The scrolling viewport of the editor. */
  get scroller(): Locator { return this.root.locator('.cm-scroller') }
  get lines(): Locator { return this.root.locator('.cm-line') }

  line(index: number): Locator { return this.lines.nth(index) }
  firstLine(): Locator { return this.lines.first() }

  async text(): Promise<string> { return this.content.innerText() }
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
    if (inLine === undefined) return this.root.locator('.cm-line span').filter({ hasText: new RegExp(`^${name}$`) }).first()
    return this.root.locator('.cm-line', { hasText: inLine }).locator('span', { hasText: new RegExp(`^${name}$`) }).first()
  }
  /** The first coloured span whose text contains `text`. */
  tokenContaining(text: string): Locator { return this.root.locator('.cm-line span').filter({ hasText: text }).first() }
  gutterNumber(lineNumber: number): Locator { return this.root.locator('.cm-gutterElement', { hasText: new RegExp(`^${lineNumber}$`) }) }
  async fontFamily(): Promise<string> { return this.scroller.evaluate((el) => getComputedStyle(el).fontFamily) }
  async scrollTo(top: number): Promise<void> { await this.scroller.evaluate((node, value) => { node.scrollTop = value }, top) }

  /** Highlighted ranges of the current selection (one per cursor or selected range). */
  get selectionRanges(): Locator { return this.root.locator('.cm-selectionBackground') }

  get changedLines(): Locator { return this.root.locator('.cm-changedLine') }
  get hunkButtons(): Locator { return this.root.locator('.cm-hunk-btn') }

  get reviewAddButtons(): Locator { return this.root.locator('.cm-review-add') }
  get blameMarks(): Locator { return this.root.locator('.cm-blame-mark') }
  get exactBlameMarks(): Locator { return this.root.locator('.cm-blame-mark:not(.estimated)') }
  get estimatedBlameMarks(): Locator { return this.root.locator('.cm-blame-mark.estimated') }
  get touchMarks(): Locator { return this.root.locator('.cm-touch-mark') }

  get stickyRows(): Locator { return this.root.locator('.cm-sticky-row') }
  get anyStickyRow(): Locator { return this.page.locator('.cm-sticky-row') }

  get sideBySide(): Locator { return this.root.locator('.cm-mergeView.side-by-side') }
  get sideBySidePanes(): Locator { return this.sideBySide.locator('.cm-editor') }

  /** Inline review comment widgets are drawn inside the editor but looked up page-wide, as the specs always did. */
  get reviewInput(): Locator { return this.page.locator('.cm-review-input') }
  get reviewTexts(): Locator { return this.page.locator('.cm-review-text') }
  get reviewComments(): Locator { return this.page.locator('.cm-review-comment') }
  get sentReviewComments(): Locator { return this.page.locator('.cm-review-comment.sent') }

  get hoverTip(): Locator { return this.page.locator('.cm-hover-tip') }
  get problemText(): Locator { return this.page.locator('.cm-problem-text') }
  get problemUnderlines(): Locator { return this.page.locator('.cm-lintRange-error') }

  /** The editor drawn inside another surface (for example the peek panel). */
  static within(page: Page, scope: Locator): EditorPage { return new EditorPage(page, scope) }
}

/** The Files tab's editor (the visible one). */
export function editorOf(page: Page): EditorPage {
  return new EditorPage(page, page.locator('.files-editor:not([hidden])'))
}

/** An editor in the Files peek panel, or any other surface that embeds the Files editor flavour. */
export function editorIn(page: Page, scope: Locator): EditorPage {
  return EditorPage.within(page, scope)
}

/**
 * The HTTP and SQL editors stay on CodeMirror whatever the Files editor becomes, so they have their own entry point
 * and their own variable-chip helpers.
 */
export class CodeMirrorEditorPage extends EditorPage {
  get variables(): Locator { return this.root.locator('.cm-hx-var') }
  get unsetVariables(): Locator { return this.root.locator('.cm-hx-var.unset') }
}

export function codeMirrorEditor(page: Page, scope: Locator): CodeMirrorEditorPage {
  return new CodeMirrorEditorPage(page, scope)
}

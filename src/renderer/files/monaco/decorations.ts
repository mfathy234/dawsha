import type * as Api from '../../../../node_modules/monaco-editor/esm/vs/editor/editor.api.js'
import type { DecorationKind, EditorDecoration } from '../editorApi'

/** Kinds that draw in the glyph margin, and that a gutter click reports. */
export const GUTTER_KINDS: ReadonlySet<DecorationKind> = new Set<DecorationKind>([
  'breakpoint', 'breakpoint-disabled', 'breakpoint-condition', 'logpoint', 'run-entry', 'test-run', 'test-pass', 'test-fail'
])

const WHOLE_LINE_KINDS: ReadonlySet<DecorationKind> = new Set<DecorationKind>([
  'current-line', 'coverage-hit', 'coverage-partial', 'coverage-miss'
])

/** One feature decoration as the Monaco decoration that draws it. */
export function decorationOptions(monaco: typeof Api, item: EditorDecoration, model: Api.editor.ITextModel, layer: string): Api.editor.IModelDeltaDecoration {
  const line = Math.min(Math.max(item.line, 1), model.getLineCount())
  const endLine = Math.min(Math.max(item.endLine ?? line, line), model.getLineCount())
  const hover = item.hover ? { value: item.hover } : undefined
  const options: Api.editor.IModelDecorationOptions = {}
  if (GUTTER_KINDS.has(item.kind)) {
    options.glyphMarginClassName = `monaco-deco-glyph cm-deco-${item.kind}`
    options.glyphMargin = { position: monaco.editor.GlyphMarginLane.Left }
    if (hover) options.glyphMarginHoverMessage = hover
  }
  if (WHOLE_LINE_KINDS.has(item.kind)) {
    options.isWholeLine = true
    options.className = `cm-deco-line cm-deco-${item.kind}`
    if (hover) options.hoverMessage = hover
  }
  if (item.after) options.after = { content: item.after, inlineClassName: `cm-deco-after cm-deco-after-${item.kind} cm-deco-layer-${layer}` }
  const range = new monaco.Range(line, item.column ?? 1, endLine, item.endColumn ?? model.getLineMaxColumn(endLine))
  return { range: options.isWholeLine || item.after ? new monaco.Range(line, 1, line, model.getLineMaxColumn(line)) : range, options }
}

import type * as Api from '../../../../node_modules/monaco-editor/esm/vs/editor/editor.api.js'
import type { ProblemMark } from '../problemMarks'
export type { ProblemMark }

const SOURCE_NOTE = ' From your last run.'
const WORD = /[\w$]/

/** A run's problems as Monaco markers: the word at the reported column, or the rest of the line when no column was printed. */
export function markersFor(monaco: typeof Api, model: Api.editor.ITextModel, marks: readonly ProblemMark[]): Api.editor.IMarkerData[] {
  const result: Api.editor.IMarkerData[] = []
  for (const mark of marks) {
    if (mark.line < 1 || mark.line > model.getLineCount()) continue
    const text = model.getLineContent(mark.line)
    let from = 1
    let to = model.getLineMaxColumn(mark.line)
    if (text.length > 0 && mark.column === undefined) from = text.length - text.trimStart().length + 1
    else if (text.length > 0 && mark.column !== undefined) {
      const at = Math.min(Math.max(mark.column - 1, 0), text.length - 1)
      let end = at
      while (end < text.length && WORD.test(text[end])) end += 1
      if (end === at) end = at + 1
      from = at + 1
      to = end + 1
    }
    result.push({
      severity: mark.severity === 'error' ? monaco.MarkerSeverity.Error : mark.severity === 'warning' ? monaco.MarkerSeverity.Warning : monaco.MarkerSeverity.Info,
      message: `${mark.message}${SOURCE_NOTE}`,
      source: mark.source,
      startLineNumber: mark.line, startColumn: from, endLineNumber: mark.line, endColumn: to
    })
  }
  return result
}

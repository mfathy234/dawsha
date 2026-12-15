import type { Extension } from '@codemirror/state'
import { changeGutter } from './changeGutter'
import type { EditorAnnotations } from './editorApi'
import { lineTouchGutter } from './lineTouchGutter'
import { reviewExtension } from './reviewEditor'

/** The CodeMirror gutters and widgets for each kind of annotation, drawn in the order the Changes view stacks them. */
export function annotationExtension(spec: EditorAnnotations): Extension {
  const out: Extension[] = []
  if (spec.touches && spec.touches.lines.size > 0) out.push(lineTouchGutter(spec.touches.lines, { open: spec.touches.open }))
  if (spec.hunks) out.push(changeGutter({ open: spec.hunks.open }))
  if (spec.review) out.push(reviewExtension(spec.review))
  return out
}

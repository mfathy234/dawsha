import type { BodyKind } from './bodyFormat'
import { formatBody, kindOfContentType } from './bodyFormat'
import { codeEditor, type CodeEditor } from './codeEditor'

export interface ViewerSource {
  text: string
  contentType: string
}

export function prettyText(source: ViewerSource): { text: string; kind: BodyKind } {
  const kind = kindOfContentType(source.contentType, source.text)
  return { text: formatBody(source.text, kind) ?? source.text, kind }
}

export function responseViewer(source: ViewerSource, mode: 'pretty' | 'raw', label: string): CodeEditor {
  if (mode === 'raw') return codeEditor({ text: source.text, kind: 'text', label, readOnly: true, wrap: true })
  const pretty = prettyText(source)
  return codeEditor({ text: pretty.text, kind: pretty.kind, label, readOnly: true })
}

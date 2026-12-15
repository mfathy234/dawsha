import type { LspContentChange, LspDiagnostic, LspPosition, LspRange } from '../../../shared/lsp'

/** Monaco counts lines and columns from 1; the language protocol counts both from 0. */
export interface MonacoPosition { lineNumber: number; column: number }
export interface MonacoRange { startLineNumber: number; startColumn: number; endLineNumber: number; endColumn: number }
export interface MonacoContentChange { range: MonacoRange; rangeLength: number; text: string }

export const toLspPosition = (position: MonacoPosition): LspPosition => ({ line: position.lineNumber - 1, character: position.column - 1 })
export const fromLspPosition = (position: LspPosition): MonacoPosition => ({ lineNumber: position.line + 1, column: position.character + 1 })

export const toLspRange = (range: MonacoRange): LspRange => ({
  start: { line: range.startLineNumber - 1, character: range.startColumn - 1 },
  end: { line: range.endLineNumber - 1, character: range.endColumn - 1 }
})

export const fromLspRange = (range: LspRange): MonacoRange => ({
  startLineNumber: range.start.line + 1, startColumn: range.start.character + 1,
  endLineNumber: range.end.line + 1, endColumn: range.end.character + 1
})

/** The edits of one model change event, in the order Monaco reports them (last in the text first), which is the order they apply cleanly. */
export const toContentChanges = (changes: readonly MonacoContentChange[]): LspContentChange[] =>
  changes.map((change) => ({ range: toLspRange(change.range), rangeLength: change.rangeLength, text: change.text }))

// Monaco marker severities: Hint 1, Info 2, Warning 4, Error 8.
const MARKER_SEVERITY = { 1: 8, 2: 4, 3: 2, 4: 1 } as const
const LSP_SEVERITY = { 8: 1, 4: 2, 2: 3, 1: 4 } as const

export interface MarkerData extends MonacoRange {
  severity: number
  message: string
  source?: string
  code?: string
  tags?: number[]
}

export function diagnosticToMarker(diagnostic: LspDiagnostic): MarkerData {
  const marker: MarkerData = { ...fromLspRange(diagnostic.range), severity: MARKER_SEVERITY[diagnostic.severity ?? 1], message: diagnostic.message }
  if (diagnostic.source) marker.source = diagnostic.source
  if (diagnostic.code !== undefined) marker.code = String(diagnostic.code)
  if (diagnostic.tags?.length) marker.tags = diagnostic.tags
  return marker
}

export function markerToDiagnostic(marker: MarkerData): LspDiagnostic {
  const diagnostic: LspDiagnostic = {
    range: toLspRange(marker), message: marker.message,
    severity: LSP_SEVERITY[marker.severity as keyof typeof LSP_SEVERITY] ?? 1
  }
  if (marker.source) diagnostic.source = marker.source
  if (marker.code) diagnostic.code = marker.code
  return diagnostic
}

// LSP CompletionItemKind (1 to 25) to Monaco CompletionItemKind.
const COMPLETION_KIND = [18, 0, 1, 2, 3, 4, 5, 7, 8, 9, 12, 13, 15, 17, 27, 19, 20, 21, 22, 16, 14, 6, 10, 11, 24]
export const completionKind = (kind: number | undefined): number => (kind ? COMPLETION_KIND[kind - 1] ?? 18 : 18)

/** LSP SymbolKind and Monaco SymbolKind list the same kinds in the same order, one apart. */
export const symbolKind = (kind: number): number => Math.max(0, Math.min(25, kind - 1))

export const DOCUMENT_HIGHLIGHT_KIND = [0, 0, 1, 2] as const
export const documentHighlightKind = (kind: number | undefined): number => DOCUMENT_HIGHLIGHT_KIND[kind ?? 1] ?? 0

export type MarkupInput = string | { value?: string; kind?: string; language?: string } | readonly MarkupInput[] | null | undefined

/** Hover and documentation text as markdown, whatever shape the server used. */
export function markupText(input: MarkupInput): string {
  if (!input) return ''
  if (typeof input === 'string') return input
  if (Array.isArray(input)) return input.map((part) => markupText(part as MarkupInput)).filter(Boolean).join('\n\n')
  const part = input as { value?: string; language?: string }
  if (part.language) return `\`\`\`${part.language}\n${part.value ?? ''}\n\`\`\``
  return part.value ?? ''
}

export interface LspTextEdit { range: LspRange; newText: string }
export interface LspWorkspaceEdit {
  changes?: Record<string, LspTextEdit[]>
  documentChanges?: Array<{ textDocument?: { uri: string }; edits?: LspTextEdit[]; kind?: string }>
}
export interface FileEdits { uri: string; edits: LspTextEdit[] }

/** The text edits of a workspace edit grouped by file; file creates, renames and deletes are not text edits and are left out. */
export function workspaceEditFiles(edit: LspWorkspaceEdit | null | undefined): FileEdits[] {
  if (!edit) return []
  const grouped = new Map<string, LspTextEdit[]>()
  const add = (uri: string, edits: LspTextEdit[]): void => { grouped.set(uri, [...(grouped.get(uri) ?? []), ...edits]) }
  for (const [uri, edits] of Object.entries(edit.changes ?? {})) add(uri, edits)
  for (const change of edit.documentChanges ?? []) if (change.textDocument && change.edits) add(change.textDocument.uri, change.edits)
  return [...grouped].map(([uri, edits]) => ({ uri, edits }))
}

export interface LspLocation { uri: string; range: LspRange }
export interface LspLocationLink { targetUri: string; targetRange: LspRange; targetSelectionRange: LspRange; originSelectionRange?: LspRange }
export interface MappedLocation { uri: string; range: MonacoRange; originSelectionRange?: MonacoRange; targetSelectionRange?: MonacoRange }

/** Locations and location links as one list of targets with Monaco ranges. */
export function mapLocations(raw: unknown): MappedLocation[] {
  const list = Array.isArray(raw) ? raw : raw ? [raw] : []
  const out: MappedLocation[] = []
  for (const value of list as Array<Partial<LspLocation & LspLocationLink>>) {
    if (value.targetUri && value.targetRange) {
      out.push({
        uri: value.targetUri, range: fromLspRange(value.targetRange),
        ...(value.originSelectionRange ? { originSelectionRange: fromLspRange(value.originSelectionRange) } : {}),
        ...(value.targetSelectionRange ? { targetSelectionRange: fromLspRange(value.targetSelectionRange) } : {})
      })
    } else if (value.uri && value.range) out.push({ uri: value.uri, range: fromLspRange(value.range) })
  }
  return out
}

export interface LspCompletionItem {
  label: string | { label: string; detail?: string; description?: string }
  kind?: number
  detail?: string
  documentation?: MarkupInput
  sortText?: string
  filterText?: string
  insertText?: string
  insertTextFormat?: 1 | 2
  textEdit?: { range?: LspRange; newText: string; insert?: LspRange; replace?: LspRange }
  additionalTextEdits?: LspTextEdit[]
  commitCharacters?: string[]
  preselect?: boolean
  tags?: number[]
  command?: { command: string; title: string; arguments?: unknown[] }
}

export interface MappedCompletion {
  label: string | { label: string; detail?: string; description?: string }
  kind: number
  insertText: string
  insertTextRules?: number
  range: MonacoRange | { insert: MonacoRange; replace: MonacoRange }
  detail?: string
  documentation?: { value: string }
  sortText?: string
  filterText?: string
  commitCharacters?: string[]
  preselect?: boolean
  tags?: number[]
  additionalTextEdits?: Array<{ range: MonacoRange; text: string }>
}

const INSERT_AS_SNIPPET = 4

export function mapCompletionItem(item: LspCompletionItem, fallback: MonacoRange): MappedCompletion {
  const edit = item.textEdit
  const range = edit?.insert && edit.replace
    ? { insert: fromLspRange(edit.insert), replace: fromLspRange(edit.replace) }
    : edit?.range ? fromLspRange(edit.range) : fallback
  const label = typeof item.label === 'string' ? item.label : item.label.label
  const documentation = markupText(item.documentation)
  const mapped: MappedCompletion = { label: item.label, kind: completionKind(item.kind), insertText: edit?.newText ?? item.insertText ?? label, range }
  if (item.insertTextFormat === 2) mapped.insertTextRules = INSERT_AS_SNIPPET
  if (item.detail) mapped.detail = item.detail
  if (documentation) mapped.documentation = { value: documentation }
  if (item.sortText) mapped.sortText = item.sortText
  if (item.filterText) mapped.filterText = item.filterText
  if (item.commitCharacters?.length) mapped.commitCharacters = item.commitCharacters
  if (item.preselect) mapped.preselect = true
  if (item.tags?.includes(1)) mapped.tags = [1]
  if (item.additionalTextEdits?.length) mapped.additionalTextEdits = item.additionalTextEdits.map((e) => ({ range: fromLspRange(e.range), text: e.newText }))
  return mapped
}

/** The items of a completion reply, which is a list or an object holding one. */
export function completionItems(raw: unknown): LspCompletionItem[] {
  if (Array.isArray(raw)) return raw as LspCompletionItem[]
  const items = (raw as { items?: LspCompletionItem[] } | null)?.items
  return Array.isArray(items) ? items : []
}

export interface LspDocumentSymbol {
  name: string
  detail?: string
  kind: number
  tags?: number[]
  range?: LspRange
  selectionRange?: LspRange
  location?: LspLocation
  containerName?: string
  children?: LspDocumentSymbol[]
}

export interface MappedSymbol {
  name: string
  detail: string
  kind: number
  tags: number[]
  range: MonacoRange
  selectionRange: MonacoRange
  children?: MappedSymbol[]
}

const EMPTY_RANGE: LspRange = { start: { line: 0, character: 0 }, end: { line: 0, character: 0 } }

export function mapSymbols(raw: unknown): MappedSymbol[] {
  if (!Array.isArray(raw)) return []
  return (raw as LspDocumentSymbol[]).map((symbol) => {
    const range = symbol.range ?? symbol.location?.range ?? EMPTY_RANGE
    const mapped: MappedSymbol = {
      name: symbol.name, detail: symbol.detail ?? symbol.containerName ?? '', kind: symbolKind(symbol.kind),
      tags: symbol.tags?.includes(1) ? [1] : [], range: fromLspRange(range), selectionRange: fromLspRange(symbol.selectionRange ?? range)
    }
    if (symbol.children?.length) mapped.children = mapSymbols(symbol.children)
    return mapped
  })
}

export interface LspSignature {
  label: string
  documentation?: MarkupInput
  parameters?: Array<{ label: string | [number, number]; documentation?: MarkupInput }>
  activeParameter?: number
}

export function mapSignatureHelp(raw: unknown): { signatures: Array<{ label: string; documentation?: { value: string }; parameters: Array<{ label: string | [number, number]; documentation?: { value: string } }>; activeParameter?: number }>; activeSignature: number; activeParameter: number } | null {
  const help = raw as { signatures?: LspSignature[]; activeSignature?: number; activeParameter?: number } | null
  if (!help?.signatures?.length) return null
  const doc = (value: MarkupInput): { documentation?: { value: string } } => { const text = markupText(value); return text ? { documentation: { value: text } } : {} }
  return {
    signatures: help.signatures.map((signature) => ({
      label: signature.label, ...doc(signature.documentation),
      parameters: (signature.parameters ?? []).map((parameter) => ({ label: parameter.label, ...doc(parameter.documentation) })),
      ...(signature.activeParameter !== undefined ? { activeParameter: signature.activeParameter } : {})
    })),
    activeSignature: help.activeSignature ?? 0,
    activeParameter: help.activeParameter ?? 0
  }
}

export interface FormattingFallback { tabSize: number; insertSpaces: boolean }
export interface FormattingRules { indentStyle?: 'tab' | 'space'; indentSize?: number; tabWidth?: number; insertFinalNewline?: boolean; trimTrailingWhitespace?: boolean }

/** The options sent with a format request: the .editorconfig of the file wins over the editor's own indent settings. */
export function formattingOptions(rules: FormattingRules | null | undefined, fallback: FormattingFallback): Record<string, unknown> {
  const tabSize = rules?.indentSize ?? rules?.tabWidth ?? fallback.tabSize
  return {
    tabSize,
    insertSpaces: rules?.indentStyle ? rules.indentStyle === 'space' : fallback.insertSpaces,
    ...(rules?.trimTrailingWhitespace !== undefined ? { trimTrailingWhitespace: rules.trimTrailingWhitespace } : {}),
    ...(rules?.insertFinalNewline !== undefined ? { insertFinalNewline: rules.insertFinalNewline } : {})
  }
}

export const SYNC_MAX_BYTES = 2 * 1024 * 1024

import type { LspDiagnostic } from '../../../shared/lsp'
import type { FileDiagnostics } from './lspStore'

export type ProblemFilter = 'all' | 'error' | 'warning'
export type ProblemSeverity = 'error' | 'warning' | 'info'
export type ProblemRow =
  | { kind: 'file'; path: string; count: number }
  | { kind: 'problem'; path: string; line: number; column: number; severity: ProblemSeverity; message: string; source: string }

export const severityOf = (diagnostic: LspDiagnostic): ProblemSeverity => (diagnostic.severity ?? 1) === 1 ? 'error' : diagnostic.severity === 2 ? 'warning' : 'info'

const accepts = (filter: ProblemFilter, severity: ProblemSeverity): boolean => filter === 'all' || filter === severity

/** The flat list the Problems panel draws: a heading per file, then its problems by position. */
export function buildRows(files: readonly FileDiagnostics[], filter: ProblemFilter): ProblemRow[] {
  const rows: ProblemRow[] = []
  for (const file of files) {
    const problems = file.diagnostics
      .map((diagnostic): ProblemRow => ({
        kind: 'problem', path: file.path, line: diagnostic.range.start.line + 1, column: diagnostic.range.start.character + 1,
        severity: severityOf(diagnostic), message: diagnostic.message,
        source: [diagnostic.source, diagnostic.code === undefined ? '' : String(diagnostic.code)].filter(Boolean).join(' ')
      }))
      .filter((row) => row.kind === 'problem' && accepts(filter, row.severity))
      .sort((a, b) => (a.kind === 'problem' && b.kind === 'problem' ? a.line - b.line || a.column - b.column : 0))
    if (problems.length === 0) continue
    rows.push({ kind: 'file', path: file.path, count: problems.length }, ...problems)
  }
  return rows
}

/** The slice of rows to draw for a scroll position, with one screen of slack on both sides. */
export function visibleWindow(total: number, rowHeight: number, scrollTop: number, viewHeight: number, overscan = 6): { start: number; end: number } {
  const start = Math.max(0, Math.floor(scrollTop / rowHeight) - overscan)
  const end = Math.min(total, Math.ceil((scrollTop + viewHeight) / rowHeight) + overscan)
  return { start, end: Math.max(start, end) }
}

import type { FileEditor } from './editorApi'
import type { FileDoc } from './fileDoc'

export type DecorationKind =
  | 'breakpoint' | 'breakpoint-disabled' | 'breakpoint-condition' | 'logpoint'
  | 'current-line' | 'inline-value'
  | 'coverage-hit' | 'coverage-partial' | 'coverage-miss'
  | 'test-run' | 'test-pass' | 'test-fail'
  | 'run-entry'
  | 'diagnostic-error' | 'diagnostic-warning' | 'diagnostic-info'

export interface EditorDecoration {
  line: number
  column?: number
  endLine?: number
  endColumn?: number
  kind: DecorationKind
  hover?: string
  after?: string
}

/** The editor-contract methods Worker 1 adds to FileEditor. Optional here so features compile and degrade before that lands. */
export interface DecoratedEditor {
  setDecorations?(layer: string, items: readonly EditorDecoration[]): void
  onGutterClick?(cb: (line: number, decoration: DecorationKind | null, event: MouseEvent) => void): () => void
  addZone?(afterLine: number, element: HTMLElement, heightPx?: number): () => void
  revealLine?(line: number, mode?: 'center' | 'top'): void
}

export function decorated(editor: FileEditor | null | undefined): DecoratedEditor {
  return (editor ?? {}) as DecoratedEditor
}

const editorListeners = new Set<() => void>()

/** Tells feature views the active file, its editor or its text changed. Cheap; listeners debounce. */
export function emitEditorChange(): void {
  for (const listener of editorListeners) listener()
}

export function onEditorChange(cb: () => void): () => void {
  editorListeners.add(cb)
  return () => editorListeners.delete(cb)
}

export type DiskConflictHandler = (doc: FileDoc) => void

let conflictHandler: DiskConflictHandler | null = null
const conflictAvailability = new Set<() => void>()

/** The merge view registers here; Worker 1's onDiskConflict hook replaces this one call during integration. */
export function onDiskConflict(handler: DiskConflictHandler): () => void {
  conflictHandler = handler
  for (const listener of conflictAvailability) listener()
  return () => {
    if (conflictHandler === handler) conflictHandler = null
  }
}

export function raiseDiskConflict(doc: FileDoc): boolean {
  if (!conflictHandler) return false
  conflictHandler(doc)
  return true
}

export function hasDiskConflictHandler(): boolean {
  return conflictHandler !== null
}

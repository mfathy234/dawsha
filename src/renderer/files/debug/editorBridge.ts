import type { SourceBreakpoint } from '../../../shared/debug'
import { openContextMenu, type ContextEntry } from '../../components/contextMenu'
import { promptDialog } from '../../components/dialogs'
import type { DecorationKind, EditorDecoration, FileEditor } from '../editorApi'
import { followEdit, linesOf } from './breakpointFollow'
import { breakpointHover, breakpointKind, inlineValues, patchBreakpoint, toggleBreakpoint, type InlineValue } from './model'
import { debugStore } from './store'
import { api } from '../../api'
import type { RunMode } from '../../../shared/debug'

export interface BridgeDoc {
  path: string
  editor: FileEditor | null
  status: string
}

export interface BridgeHost {
  /** The path as the debug service names it: relative to the checkout folder. */
  relative(path: string): string
  runEntry(configId: string, mode: RunMode): void
}

interface Attached {
  doc: BridgeDoc
  editor: FileEditor
  off: () => void
  stop: { line: number; values: InlineValue[] } | null
  /** The file's lines as the breakpoints last saw them, kept only while the file has breakpoints. */
  lines: string[] | null
  timer: number | undefined
}

const FOLLOW_MS = 250
const BREAKPOINT_KINDS: ReadonlySet<DecorationKind> = new Set<DecorationKind>(['breakpoint', 'breakpoint-disabled', 'breakpoint-condition', 'logpoint'])

/** Draws breakpoints, the line a session stopped on, inline values and the run entry in editors, and turns gutter clicks into breakpoint edits. */
export class EditorBridge {
  private readonly attached = new Map<BridgeDoc, Attached>()
  private stopLocation: { file: string; line: number } | null = null
  private values: InlineValue[] = []

  constructor(private readonly host: BridgeHost) {
    debugStore.subscribe(() => this.redrawAll())
  }

  get supported(): boolean {
    return [...this.attached.values()].length > 0
  }

  attach(doc: BridgeDoc): void {
    if (doc.status !== 'ready' || !doc.editor || this.attached.has(doc)) return
    const editor = doc.editor
    const entry: Attached = { doc, editor, off: editor.onGutterClick((line, kind, event) => this.gutter(doc, line, kind, event)), stop: null, lines: null, timer: undefined }
    this.attached.set(doc, entry)
    editor.onDirty(() => this.scheduleFollow(entry))
    this.draw(entry)
  }

  detach(doc: BridgeDoc): void {
    const entry = this.attached.get(doc)
    window.clearTimeout(entry?.timer)
    entry?.off()
    this.attached.delete(doc)
  }

  /** The session stopped here (or resumed: null). Values are the inline text for the top frame. */
  setStop(location: { file: string; line: number } | null, locals: readonly { name: string; value: string; ref: number }[] = []): void {
    this.stopLocation = location
    this.values = []
    if (location) {
      const entry = [...this.attached.values()].find((item) => this.host.relative(item.doc.path) === location.file)
      if (entry) {
        const lines = Array.from({ length: Math.min(location.line, entry.editor.lineCount()) }, (_, index) => ({ line: index + 1, text: entry.editor.lineText(index + 1) })).slice(-40)
        this.values = inlineValues(lines, locals.map((item) => ({ ...item })), location.line)
        entry.editor.revealLine(location.line, 'center')
      }
    }
    this.redrawAll()
  }

  redrawAll(): void {
    for (const entry of this.attached.values()) this.draw(entry)
  }

  private scheduleFollow(entry: Attached): void {
    if (!entry.lines || this.attached.get(entry.doc) !== entry) return
    window.clearTimeout(entry.timer)
    entry.timer = window.setTimeout(() => this.follow(entry), FOLLOW_MS)
  }

  /** Breakpoints move with the lines they were set on, and the moved lines are saved. */
  private follow(entry: Attached): void {
    if (this.attached.get(entry.doc) !== entry || !entry.lines) return
    const file = this.host.relative(entry.doc.path)
    const list = debugStore.breakpoints[file] ?? []
    const after = linesOf(entry.editor.lineCount(), (line) => entry.editor.lineText(line))
    const moved = followEdit(entry.lines, after, list)
    entry.lines = moved.length > 0 ? after : null
    if (moved.length !== list.length || moved.some((item, index) => item.line !== list[index]?.line)) this.setList(file, moved)
  }

  private draw(entry: Attached): void {
    const file = this.host.relative(entry.doc.path)
    if (!entry.lines && (debugStore.breakpoints[file]?.length ?? 0) > 0) entry.lines = linesOf(entry.editor.lineCount(), (line) => entry.editor.lineText(line))
    const items: EditorDecoration[] = (debugStore.breakpoints[file] ?? []).map((item) => ({
      line: item.line,
      kind: breakpointKind(item),
      hover: debugStore.unverified.has(`${file}:${item.line}`) ? `${breakpointHover(item)} (not bound yet)` : breakpointHover(item)
    }))
    if (this.stopLocation?.file === file) items.push({ line: this.stopLocation.line, kind: 'current-line' }, ...this.values.map((value): EditorDecoration => ({ line: value.line, kind: 'inline-value', after: value.after })))
    const entries = debugStore.configs.filter((config) => config.entry?.path === file)
    for (const config of entries) if (config.entry) items.push({ line: config.entry.line, kind: 'run-entry', hover: 'Run, debug or run with Hot Reload' })
    entry.editor.setDecorations('debug', items)
  }

  private gutter(doc: BridgeDoc, line: number, kind: DecorationKind | null, event: MouseEvent): void {
    const file = this.host.relative(doc.path)
    if (kind === 'run-entry') return this.entryMenu(file, line, event)
    if (kind !== null && !BREAKPOINT_KINDS.has(kind)) return
    const list = debugStore.breakpoints[file] ?? []
    const existing = list.find((item) => item.line === line)
    if (existing && event.shiftKey) return this.editMenu(file, existing, event)
    this.setList(file, toggleBreakpoint(list, line))
  }

  toggleAt(path: string, line: number): void {
    const file = this.host.relative(path)
    this.setList(file, toggleBreakpoint(debugStore.breakpoints[file] ?? [], line))
  }

  setList(file: string, items: SourceBreakpoint[]): void {
    debugStore.setBreakpointList(file, items)
    if (debugStore.folder && typeof api.debug?.setBreakpoints === 'function') void api.debug.setBreakpoints(debugStore.folder, file, items).catch(() => undefined)
  }

  private entryMenu(file: string, line: number, event: MouseEvent): void {
    const config = debugStore.configs.find((item) => item.entry?.path === file && item.entry.line === line) ?? debugStore.configs.find((item) => item.entry?.path === file)
    if (!config) return
    const entries: ContextEntry[] = [
      { heading: config.entry ? `Main in ${file.split('/').pop()}` : config.name },
      { label: `Run ${config.app}`, keys: 'Ctrl+F5', run: () => this.host.runEntry(config.id, 'run') },
      { label: `Debug ${config.app}`, keys: 'F5', disabled: !config.canDebug, run: () => this.host.runEntry(config.id, 'debug') },
      { label: `Run ${config.app} with Hot Reload`, disabled: !config.canHot, run: () => this.host.runEntry(config.id, 'hot') }
    ]
    openContextMenu({ x: event.clientX, y: event.clientY, label: 'Run', entries })
  }

  editMenu(file: string, item: SourceBreakpoint, event: { clientX: number; clientY: number }): void {
    const patch = (change: Partial<SourceBreakpoint>): void => this.setList(file, patchBreakpoint(debugStore.breakpoints[file] ?? [], item.line, change))
    const ask = async (title: string, label: string, initial: string | undefined, key: 'condition' | 'hitCondition' | 'logMessage'): Promise<void> => {
      const value = await promptDialog({ title, label, initial: initial ?? '', confirmLabel: 'Save' })
      if (value !== null) patch({ [key]: value || undefined })
    }
    openContextMenu({
      x: event.clientX, y: event.clientY, label: `Breakpoint on line ${item.line}`,
      entries: [
        { label: item.enabled ? 'Disable breakpoint' : 'Enable breakpoint', run: () => patch({ enabled: !item.enabled }) },
        { label: 'Add condition...', run: () => void ask(`Condition for line ${item.line}`, 'Stop only when this is true', item.condition, 'condition') },
        { label: 'Add hit count...', run: () => void ask(`Hit count for line ${item.line}`, 'Stop when the hit count is, for example, 3 or >= 5', item.hitCondition, 'hitCondition') },
        { label: 'Add logpoint...', run: () => void ask(`Logpoint for line ${item.line}`, 'Message to write to the debug console, with {expressions}', item.logMessage, 'logMessage') },
        'separator',
        { label: 'Remove breakpoint', run: () => this.setList(file, toggleBreakpoint(debugStore.breakpoints[file] ?? [], item.line)) }
      ]
    })
  }
}

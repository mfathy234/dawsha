export const PANEL_MIN_HEIGHT = 120
export const PANEL_DEFAULT_HEIGHT = 220
export const PANEL_MAX_FRACTION = 0.7
/** Below this window width the inspector hides itself, whatever the toggle says. */
export const INSPECTOR_MIN_WIDTH = 1180

export const EXPLORER_WIDTH = { min: 200, max: 560, fallback: 280 }
export const INSPECTOR_WIDTH = { min: 200, max: 520, fallback: 260 }

export const EDITOR_FONT_MIN = 11
export const EDITOR_FONT_MAX = 20
export const EDITOR_FONT_DEFAULT = 13

export interface EditorPrefs {
  fontSize: number
  wrap: boolean
}

export const defaultEditorPrefs = (): EditorPrefs => ({ fontSize: EDITOR_FONT_DEFAULT, wrap: false })

/** A font size as a whole number inside the range the editor offers; anything else is the default. */
export function clampFontSize(size: unknown): number {
  if (typeof size !== 'number' || !Number.isFinite(size)) return EDITOR_FONT_DEFAULT
  return Math.min(Math.max(Math.round(size), EDITOR_FONT_MIN), EDITOR_FONT_MAX)
}

export type InspectorTab = 'outline' | 'activity'
export type SectionId = 'changes' | 'open' | 'tree'

export interface FilesLayout {
  sections: Record<SectionId, boolean>
  inspector: { open: boolean; tab: InspectorTab }
  explorer: { open: boolean }
  panel: { minimised: boolean; height: number }
  editor: EditorPrefs
  /** Column widths in pixels, dragged by the splitters. */
  widths: { explorer: number; inspector: number }
  /** The view the activity rail shows in the left column. */
  rail: string
  /** The editor is split in two groups. */
  split: boolean
}

export const defaultLayout = (): FilesLayout => ({
  sections: { changes: true, open: true, tree: true },
  inspector: { open: true, tab: 'outline' },
  explorer: { open: true },
  panel: { minimised: true, height: PANEL_DEFAULT_HEIGHT },
  editor: defaultEditorPrefs(),
  widths: { explorer: EXPLORER_WIDTH.fallback, inspector: INSPECTOR_WIDTH.fallback },
  rail: 'files',
  split: false
})

export function clampWidth(range: { min: number; max: number; fallback: number }, width: unknown): number {
  if (typeof width !== 'number' || !Number.isFinite(width)) return range.fallback
  return Math.min(Math.max(Math.round(width), range.min), range.max)
}

/** The panel height that fits: not under its minimum, and never more than most of the main area. */
export function clampPanelHeight(height: number, available: number): number {
  const max = Math.max(PANEL_MIN_HEIGHT, Math.floor(available * PANEL_MAX_FRACTION))
  const wanted = Number.isFinite(height) ? Math.round(height) : PANEL_DEFAULT_HEIGHT
  return Math.min(Math.max(wanted, PANEL_MIN_HEIGHT), max)
}

/** A saved layout read back from storage, with anything missing or wrong replaced by the default. */
export function parseLayout(raw: unknown): FilesLayout {
  const base = defaultLayout()
  if (typeof raw !== 'object' || raw === null) return base
  const value = raw as Record<string, unknown>
  const sections = typeof value.sections === 'object' && value.sections !== null ? (value.sections as Record<string, unknown>) : {}
  const inspector = typeof value.inspector === 'object' && value.inspector !== null ? (value.inspector as Record<string, unknown>) : {}
  const explorer = typeof value.explorer === 'object' && value.explorer !== null ? (value.explorer as Record<string, unknown>) : {}
  const editor = typeof value.editor === 'object' && value.editor !== null ? (value.editor as Record<string, unknown>) : {}
  const widths = typeof value.widths === 'object' && value.widths !== null ? (value.widths as Record<string, unknown>) : {}
  const panel = typeof value.panel === 'object' && value.panel !== null ? (value.panel as Record<string, unknown>) : {}
  return {
    sections: {
      changes: typeof sections.changes === 'boolean' ? sections.changes : base.sections.changes,
      open: typeof sections.open === 'boolean' ? sections.open : base.sections.open,
      tree: typeof sections.tree === 'boolean' ? sections.tree : base.sections.tree
    },
    inspector: {
      open: typeof inspector.open === 'boolean' ? inspector.open : base.inspector.open,
      tab: inspector.tab === 'activity' ? 'activity' : 'outline'
    },
    explorer: { open: typeof explorer.open === 'boolean' ? explorer.open : base.explorer.open },
    panel: {
      minimised: typeof panel.minimised === 'boolean' ? panel.minimised : base.panel.minimised,
      height: typeof panel.height === 'number' && Number.isFinite(panel.height) ? Math.min(Math.max(Math.round(panel.height), PANEL_MIN_HEIGHT), 2000) : base.panel.height
    },
    editor: { fontSize: clampFontSize(editor.fontSize), wrap: typeof editor.wrap === 'boolean' ? editor.wrap : base.editor.wrap },
    widths: { explorer: clampWidth(EXPLORER_WIDTH, widths.explorer), inspector: clampWidth(INSPECTOR_WIDTH, widths.inspector) },
    rail: typeof value.rail === 'string' && value.rail.length > 0 && value.rail.length < 64 ? value.rail : base.rail,
    split: typeof value.split === 'boolean' ? value.split : base.split
  }
}

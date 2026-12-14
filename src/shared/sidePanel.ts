/** The Side panel layout: one session beside a panel of Session, Changes, Plan, Checks, In this chat and HTTP. */
export type SidePanelTab = 'session' | 'changes' | 'plan' | 'checks' | 'inventory' | 'http'

export interface SidePanelSettings {
  open: boolean
  width: number
  tab: SidePanelTab
  /** Desktop app style: the panel is docked beside the grid or a maximized session, from the toolbar toggle. */
  docked: boolean
  /** Sections of the In this chat tab the person folded: todo, connectors, files, commands, skills, artifacts, pulls, helpers. */
  inventoryFolded: InventorySection[]
  /** The order of the In this chat cards (and their summary tiles), top first; always every section once. */
  inventoryOrder: InventorySection[]
  /** How tall the In this chat rows are: comfortable (the default) or compact, for small windows. */
  inventoryDensity: InventoryDensity
}

export type InventoryDensity = 'comfortable' | 'compact'
export const INVENTORY_DENSITIES: readonly InventoryDensity[] = ['comfortable', 'compact']
export const isInventoryDensity = (value: unknown): value is InventoryDensity => INVENTORY_DENSITIES.includes(value as InventoryDensity)

export type InventorySection = 'todo' | 'connectors' | 'files' | 'commands' | 'skills' | 'artifacts' | 'pulls' | 'helpers' | 'ports'
export const INVENTORY_SECTIONS: readonly InventorySection[] = ['todo', 'connectors', 'files', 'commands', 'skills', 'artifacts', 'pulls', 'helpers', 'ports']
const isInventorySection = (value: unknown): value is InventorySection => INVENTORY_SECTIONS.includes(value as InventorySection)

/** Sections added after people had saved an order, and the card each one joins right after. */
const ANCHORED: readonly (readonly [InventorySection, InventorySection])[] = [['commands', 'files'], ['pulls', 'artifacts']]

/** A saved card order kept whole: unknown ids and repeats dropped, sections it lacks appended in the default order, except Commands, which sits right after Files, and Pull requests, right after Artifacts (older saves lack them). */
export function sanitizeInventoryOrder(value: unknown): InventorySection[] {
  const saved = Array.isArray(value) ? [...new Set(value.filter(isInventorySection))] : []
  const anchored = new Set(ANCHORED.map(([id]) => id))
  const result = [...saved, ...INVENTORY_SECTIONS.filter((id) => !saved.includes(id) && !anchored.has(id))]
  for (const [id, after] of ANCHORED) {
    if (!saved.includes(id)) result.splice(result.includes(after) ? result.indexOf(after) + 1 : result.length, 0, id)
  }
  return result
}

/** The order with the section moved to an index (counted in the result, kept inside the list). */
export function moveInventorySection(order: readonly InventorySection[], id: InventorySection, index: number): InventorySection[] {
  const from = order.indexOf(id)
  if (from < 0) return [...order]
  const rest = order.filter((entry) => entry !== id)
  const to = Math.min(rest.length, Math.max(0, Math.round(index)))
  return [...rest.slice(0, to), id, ...rest.slice(to)]
}

/** The order with the section one place up (-1) or down (1). */
export const nudgeInventorySection = (order: readonly InventorySection[], id: InventorySection, step: -1 | 1): InventorySection[] => moveInventorySection(order, id, order.indexOf(id) + step)

/** The tab strip draws the short label under an icon so all five fit at the narrowest panel; the full label is the heading, tooltip and accessible name. */
export const SIDE_PANEL_TABS: readonly { id: SidePanelTab; label: string; short: string }[] = [
  { id: 'session', label: 'Session', short: 'Session' },
  { id: 'changes', label: 'Changes', short: 'Changes' },
  { id: 'plan', label: 'Plan', short: 'Plan' },
  { id: 'checks', label: 'Checks', short: 'Checks' },
  { id: 'inventory', label: 'In this chat', short: 'Chat' },
  { id: 'http', label: 'HTTP', short: 'HTTP' }
]

export const DEFAULT_SIDE_PANEL_WIDTH = 380
export const MIN_SIDE_PANEL_WIDTH = 280
export const MAX_SIDE_PANEL_WIDTH = 640
/** The session beside the panel never gets narrower than this, so its title stays readable. */
export const MIN_SESSION_WIDTH = 480
/** The space the panel keeps to its right edge. */
export const PANEL_GUTTER = 12

export const DEFAULT_SIDE_PANEL: SidePanelSettings = { open: true, width: DEFAULT_SIDE_PANEL_WIDTH, tab: 'session', docked: false, inventoryFolded: [], inventoryOrder: [...INVENTORY_SECTIONS], inventoryDensity: 'comfortable' }

export const isSidePanelTab = (value: unknown): value is SidePanelTab => SIDE_PANEL_TABS.some((tab) => tab.id === value)

/** A saved or dragged width kept inside the limits; the default for anything that is not a number. */
export function clampSidePanelWidth(value: unknown): number {
  if (typeof value !== 'number' || !Number.isFinite(value)) return DEFAULT_SIDE_PANEL_WIDTH
  return Math.round(Math.min(MAX_SIDE_PANEL_WIDTH, Math.max(MIN_SIDE_PANEL_WIDTH, value)))
}

/** The width to draw: the wanted one, narrowed so the session keeps its minimum on a small window. */
export function fitSidePanelWidth(wanted: number, available: number): number {
  const room = Math.max(MIN_SIDE_PANEL_WIDTH, available - MIN_SESSION_WIDTH - PANEL_GUTTER)
  return Math.min(clampSidePanelWidth(wanted), room)
}

export function sanitizeSidePanel(value: unknown): SidePanelSettings {
  const raw = typeof value === 'object' && value !== null ? (value as Record<string, unknown>) : {}
  return {
    open: raw.open !== false,
    width: clampSidePanelWidth(raw.width),
    tab: isSidePanelTab(raw.tab) ? raw.tab : DEFAULT_SIDE_PANEL.tab,
    docked: raw.docked === true,
    inventoryFolded: Array.isArray(raw.inventoryFolded) ? [...new Set(raw.inventoryFolded.filter(isInventorySection))] : [],
    inventoryOrder: sanitizeInventoryOrder(raw.inventoryOrder),
    inventoryDensity: isInventoryDensity(raw.inventoryDensity) ? raw.inventoryDensity : 'comfortable'
  }
}

export interface DockInput {
  view: string
  sessionsLayout: string
  frame: string
  docked: boolean
}

/** Desktop app style (the Sidebar frame) can dock the panel beside the grid or one maximized session; the Board has no room for it. */
export const panelDockedOn = (input: DockInput): boolean => input.view === 'grid' && input.frame === 'sidebar' && input.docked && input.sessionsLayout !== 'board' && input.sessionsLayout !== 'panel'

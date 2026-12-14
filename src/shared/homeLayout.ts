/** Home dashboard: which widgets show, in what order and at what size. Pure, so the settings schema and the view share it. */

export const WIDGET_IDS = ['brief', 'summary', 'week', 'focus', 'needs', 'sessions', 'projects', 'todo', 'recap', 'prs', 'usage', 'scheduled', 'resume', 'actions', 'ports'] as const
export type WidgetId = (typeof WIDGET_IDS)[number]

/** The grid is 12 columns wide; heights count rows of a fixed height that the density sets. */
export const GRID_COLUMNS = 12
export const MAX_ROWS = 12

export interface WidgetInfo {
  title: string
  description: string
  w: number
  h: number
  minW: number
  minH: number
}

export const WIDGETS: Record<WidgetId, WidgetInfo> = {
  brief: { title: 'Brief', description: 'Today at a glance: sessions, time worked, spend and changes.', w: 12, h: 2, minW: 4, minH: 2 },
  summary: { title: 'Day summary', description: 'Your day in words, an hour-by-hour chart, time per project, notes and a standup to copy.', w: 8, h: 7, minW: 5, minH: 4 },
  needs: { title: 'Needs you', description: 'Sessions waiting on an answer or finished unseen, with quick replies.', w: 4, h: 3, minW: 3, minH: 2 },
  sessions: { title: 'Live sessions', description: 'Open sessions with their state, plan progress and latest note.', w: 4, h: 4, minW: 3, minH: 2 },
  todo: { title: 'To-do', description: 'Your own to-dos next to the plans your agents are working through.', w: 5, h: 5, minW: 3, minH: 3 },
  week: { title: 'This week', description: 'Hours worked each day, your streak and how the week compares to the last.', w: 4, h: 5, minW: 3, minH: 3 },
  focus: { title: 'Focus timer', description: 'A 25-minute focus timer with short breaks.', w: 3, h: 5, minW: 2, minH: 4 },
  projects: { title: 'Projects', description: 'Your projects with open sessions, today’s time and spend.', w: 6, h: 6, minW: 3, minH: 3 },
  recap: { title: 'What I worked on', description: 'Today’s sessions and commits, ready to copy as a standup.', w: 6, h: 6, minW: 3, minH: 3 },
  prs: { title: 'Pull requests', description: 'Pull requests that need you, wait on others or are ready to merge.', w: 6, h: 5, minW: 3, minH: 3 },
  usage: { title: 'Usage', description: 'Spend and tokens over the last 7 days.', w: 6, h: 5, minW: 3, minH: 3 },
  resume: { title: 'Pick up', description: 'Recent conversations to resume.', w: 6, h: 5, minW: 3, minH: 3 },
  scheduled: { title: 'Scheduled', description: 'Upcoming scheduled runs and the prompt queue.', w: 3, h: 5, minW: 2, minH: 3 },
  actions: { title: 'Quick actions', description: 'Start a session, resume, open the Board and more.', w: 3, h: 5, minW: 2, minH: 3 },
  ports: { title: 'Dev ports', description: 'The dev servers listening on this computer, with their address, the session that started them and a way to stop them.', w: 4, h: 5, minW: 2, minH: 3 }
}

export interface HomeWidget {
  id: WidgetId
  /** Columns out of 12. */
  w: number
  /** Rows. */
  h: number
}

export type HomeDensity = 'comfortable' | 'compact'

export interface HomeLayout {
  widgets: HomeWidget[]
  density: HomeDensity
  /** Open Home when Dawsha starts (once there is a project). */
  openOnStart: boolean
}

const widget = (id: WidgetId, w = WIDGETS[id].w, h = WIDGETS[id].h): HomeWidget => ({ id, w, h })

/** Ready-made layouts the owner can start from; each fills its rows without holes on the 12-column grid. */
export const HOME_PRESETS: { id: string; title: string; description: string; widgets: () => HomeWidget[] }[] = [
  { id: 'overview', title: 'Overview', description: 'Everything, the day first.', widgets: () => (['brief', 'summary', 'needs', 'sessions', 'todo', 'week', 'focus', 'projects', 'recap', 'prs', 'usage', 'resume', 'scheduled', 'actions'] as const).map(id => widget(id)).concat(widget('ports', 12, 4)) },
  { id: 'focus', title: 'Focus', description: 'What needs you, your list and a timer.', widgets: () => [widget('brief'), widget('needs', 4, 4), widget('sessions', 5, 4), widget('focus', 3, 4), widget('todo', 8, 5), widget('actions', 4, 5)] },
  { id: 'review', title: 'Review', description: 'Pull requests and what changed today.', widgets: () => [widget('brief'), widget('prs', 7, 6), widget('needs', 5, 6), widget('recap', 7, 6), widget('resume', 5, 6)] },
  { id: 'planning', title: 'Planning', description: 'Your day, your week and what comes next.', widgets: () => [widget('summary', 8, 7), widget('week', 4, 7), widget('todo', 6, 6), widget('projects', 6, 6), widget('scheduled', 4, 4), widget('usage', 8, 4)] }
]

export const defaultHomeLayout = (): HomeLayout => ({ widgets: HOME_PRESETS[0].widgets(), density: 'comfortable', openOnStart: true })

const isWidgetId = (value: unknown): value is WidgetId => typeof value === 'string' && (WIDGET_IDS as readonly string[]).includes(value)
// Layouts saved before the 12-column grid kept a named width.
const OLD_WIDTH: Record<string, number> = { s: 3, m: 6, l: 9, w: 12 }

/** Keeps a size inside the widget's minimum and the grid. */
export function clampSize(id: WidgetId, w: number, h: number): { w: number; h: number } {
  const info = WIDGETS[id]
  const whole = (value: number, min: number, max: number, fallback: number): number => Number.isFinite(value) ? Math.max(min, Math.min(max, Math.round(value))) : fallback
  return { w: whole(w, info.minW, GRID_COLUMNS, info.w), h: whole(h, info.minH, MAX_ROWS, info.h) }
}

export function sanitizeHomeLayout(value: unknown): HomeLayout {
  if (typeof value !== 'object' || value === null) return defaultHomeLayout()
  const raw = value as { widgets?: unknown; openOnStart?: unknown; density?: unknown }
  const density: HomeDensity = raw.density === 'compact' ? 'compact' : 'comfortable'
  const openOnStart = raw.openOnStart !== false
  if (!Array.isArray(raw.widgets)) return { ...defaultHomeLayout(), density, openOnStart }
  const seen = new Set<WidgetId>()
  const widgets: HomeWidget[] = []
  for (const item of raw.widgets) {
    if (typeof item !== 'object' || item === null) continue
    const { id, w, h, size } = item as { id?: unknown; w?: unknown; h?: unknown; size?: unknown }
    if (!isWidgetId(id) || seen.has(id)) continue
    seen.add(id)
    const width = typeof w === 'number' ? w : typeof size === 'string' && size in OLD_WIDTH ? OLD_WIDTH[size] : WIDGETS[id].w
    widgets.push({ id, ...clampSize(id, width, typeof h === 'number' ? h : WIDGETS[id].h) })
  }
  return { widgets, density, openOnStart }
}

/** Widgets not on the dashboard, for the Add widget gallery. */
export const hiddenWidgets = (layout: HomeLayout): WidgetId[] => WIDGET_IDS.filter(id => !layout.widgets.some(item => item.id === id))

/** Moves a widget to `index` in the final order; out-of-range indexes clamp. */
export function moveWidget(layout: HomeLayout, id: WidgetId, index: number): HomeLayout {
  const from = layout.widgets.findIndex(item => item.id === id)
  if (from < 0) return layout
  const widgets = layout.widgets.filter(item => item.id !== id)
  const to = Math.max(0, Math.min(widgets.length, index))
  if (to === from) return layout
  widgets.splice(to, 0, layout.widgets[from])
  return { ...layout, widgets }
}

export const resizeWidget = (layout: HomeLayout, id: WidgetId, w: number, h: number): HomeLayout =>
  ({ ...layout, widgets: layout.widgets.map(item => item.id === id ? { id, ...clampSize(id, w, h) } : item) })

export const removeWidget = (layout: HomeLayout, id: WidgetId): HomeLayout =>
  ({ ...layout, widgets: layout.widgets.filter(item => item.id !== id) })

/** Adds a widget at its default size, at `index` (the end when left out); puts back a removed one where it was. */
export function addWidget(layout: HomeLayout, id: WidgetId, index = layout.widgets.length, size?: { w: number; h: number }): HomeLayout {
  if (layout.widgets.some(item => item.id === id)) return layout
  const widgets = [...layout.widgets]
  widgets.splice(Math.max(0, Math.min(widgets.length, index)), 0, { id, ...clampSize(id, size?.w ?? WIDGETS[id].w, size?.h ?? WIDGETS[id].h) })
  return { ...layout, widgets }
}

export function applyPreset(layout: HomeLayout, presetId: string): HomeLayout {
  const preset = HOME_PRESETS.find(item => item.id === presetId)
  return preset ? { ...layout, widgets: preset.widgets() } : layout
}

/** Columns a widget takes on a grid narrower than 12: half as many on 6, all of them on 1. */
export const spanFor = (w: number, columns: number): number => columns >= GRID_COLUMNS ? w : columns === 1 ? 1 : Math.min(columns, Math.max(1, Math.round((w * columns) / GRID_COLUMNS)))

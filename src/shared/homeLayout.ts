/** Home dashboard: which widgets show, in what order and at what width. Pure, so the settings schema and the view share it. */

export const WIDGET_IDS = ['brief', 'summary', 'week', 'focus', 'needs', 'sessions', 'projects', 'todo', 'recap', 'prs', 'usage', 'scheduled', 'resume', 'actions'] as const
export type WidgetId = (typeof WIDGET_IDS)[number]

/** Columns a widget spans on the 4-column grid: small, medium, large, full width. */
export const WIDGET_SIZES = ['s', 'm', 'l', 'w'] as const
export type WidgetSize = (typeof WIDGET_SIZES)[number]
export const SIZE_SPAN: Record<WidgetSize, number> = { s: 1, m: 2, l: 3, w: 4 }
export const SIZE_LABEL: Record<WidgetSize, string> = { s: 'Small', m: 'Medium', l: 'Large', w: 'Full width' }

export interface WidgetInfo {
  title: string
  description: string
  size: WidgetSize
}

export const WIDGETS: Record<WidgetId, WidgetInfo> = {
  brief: { title: 'Brief', description: 'Today at a glance: sessions, time worked, spend and changes.', size: 'w' },
  summary: { title: 'Day summary', description: 'Your day in words, an hour-by-hour chart, time per project, notes and a standup to copy.', size: 'w' },
  week: { title: 'This week', description: 'Hours worked each day, your streak and how the week compares to the last.', size: 'm' },
  focus: { title: 'Focus timer', description: 'A 25-minute focus timer with short breaks.', size: 's' },
  needs: { title: 'Needs you', description: 'Sessions waiting on an answer or finished unseen, with quick replies.', size: 'm' },
  sessions: { title: 'Live sessions', description: 'Open sessions with their state, plan progress and latest note.', size: 'm' },
  projects: { title: 'Projects', description: 'Your projects with open sessions, today’s time and spend.', size: 'm' },
  todo: { title: 'To-do', description: 'Your own to-dos next to the plans your agents are working through.', size: 'm' },
  recap: { title: 'What I worked on', description: 'Today’s sessions and commits, ready to copy as a standup.', size: 'm' },
  prs: { title: 'Pull requests', description: 'Pull requests that need you, wait on others or are ready to merge.', size: 'm' },
  usage: { title: 'Usage', description: 'Spend and tokens over the last 7 days.', size: 'm' },
  scheduled: { title: 'Scheduled', description: 'Upcoming scheduled runs and the prompt queue.', size: 's' },
  resume: { title: 'Pick up', description: 'Recent conversations to resume.', size: 'm' },
  actions: { title: 'Quick actions', description: 'Start a session, resume, open the Board and more.', size: 's' }
}

export interface HomeWidget {
  id: WidgetId
  size: WidgetSize
}

export interface HomeLayout {
  widgets: HomeWidget[]
  /** Open Home when Dawsha starts (once there is a project). */
  openOnStart: boolean
}

const DEFAULT_ORDER: readonly WidgetId[] = ['brief', 'summary', 'needs', 'sessions', 'todo', 'week', 'projects', 'recap', 'prs', 'usage', 'resume', 'focus', 'scheduled', 'actions']

export const defaultHomeLayout = (): HomeLayout => ({ widgets: DEFAULT_ORDER.map(id => ({ id, size: WIDGETS[id].size })), openOnStart: true })

const isWidgetId = (value: unknown): value is WidgetId => typeof value === 'string' && (WIDGET_IDS as readonly string[]).includes(value)
const isSize = (value: unknown): value is WidgetSize => typeof value === 'string' && (WIDGET_SIZES as readonly string[]).includes(value)

export function sanitizeHomeLayout(value: unknown): HomeLayout {
  if (typeof value !== 'object' || value === null) return defaultHomeLayout()
  const raw = value as { widgets?: unknown; openOnStart?: unknown }
  if (!Array.isArray(raw.widgets)) return { ...defaultHomeLayout(), openOnStart: raw.openOnStart !== false }
  const seen = new Set<WidgetId>()
  const widgets: HomeWidget[] = []
  for (const item of raw.widgets) {
    if (typeof item !== 'object' || item === null) continue
    const { id, size } = item as { id?: unknown; size?: unknown }
    if (!isWidgetId(id) || seen.has(id)) continue
    seen.add(id)
    widgets.push({ id, size: isSize(size) ? size : WIDGETS[id].size })
  }
  return { widgets, openOnStart: raw.openOnStart !== false }
}

/** Widgets not on the dashboard, for the Add widget gallery. */
export const hiddenWidgets = (layout: HomeLayout): WidgetId[] => WIDGET_IDS.filter(id => !layout.widgets.some(widget => widget.id === id))

/** Moves a widget to `index` in the final order; out-of-range indexes clamp. */
export function moveWidget(layout: HomeLayout, id: WidgetId, index: number): HomeLayout {
  const from = layout.widgets.findIndex(widget => widget.id === id)
  if (from < 0) return layout
  const widgets = layout.widgets.filter(widget => widget.id !== id)
  const to = Math.max(0, Math.min(widgets.length, index))
  if (to === from) return layout
  widgets.splice(to, 0, layout.widgets[from])
  return { ...layout, widgets }
}

export const resizeWidget = (layout: HomeLayout, id: WidgetId, size: WidgetSize): HomeLayout =>
  ({ ...layout, widgets: layout.widgets.map(widget => widget.id === id ? { ...widget, size } : widget) })

export const removeWidget = (layout: HomeLayout, id: WidgetId): HomeLayout =>
  ({ ...layout, widgets: layout.widgets.filter(widget => widget.id !== id) })

export const addWidget = (layout: HomeLayout, id: WidgetId): HomeLayout =>
  layout.widgets.some(widget => widget.id === id) ? layout : { ...layout, widgets: [...layout.widgets, { id, size: WIDGETS[id].size }] }

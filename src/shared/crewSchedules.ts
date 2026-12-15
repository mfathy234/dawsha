import { blankMember, type CrewMember } from './crew'

const days = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'] as const
export const cadences = ['Weekdays', 'Daily', ...days] as const

export interface Schedule {
  id: string
  projectId: string
  folder: string
  title: string
  prompt: string
  cadence: typeof cadences[number]
  time: string
  paused: boolean
  lastDay: string
  issue: string
}

function valid(value: unknown): value is Schedule {
  if (!value || typeof value !== 'object') return false
  const entry = value as Schedule
  return typeof entry.id === 'string' && /^schedule-[a-z0-9-]{1,40}$/.test(entry.id)
    && [entry.projectId, entry.folder, entry.title, entry.prompt].every((s) => typeof s === 'string' && s.trim() !== '' && !s.includes('\0'))
    && entry.title.length <= 80 && entry.prompt.length <= 4000
    && cadences.includes(entry.cadence) && typeof entry.paused === 'boolean'
    && typeof entry.time === 'string' && /^([01]\d|2[0-3]):[0-5]\d$/.test(entry.time)
    && typeof entry.lastDay === 'string' && typeof entry.issue === 'string'
}

export function sanitizeSchedules(rows: unknown): Schedule[] {
  if (!Array.isArray(rows)) return []
  const ids = new Set<string>()
  return rows.filter(valid).filter(({ id }) => !ids.has(id) && ids.add(id))
}

export function readSchedules(raw: string | null): Schedule[] {
  try {
    return sanitizeSchedules(JSON.parse(raw ?? '[]'))
  } catch {
    return []
  }
}

const pad = (value: number): string => String(value).padStart(2, '0')

export function claimSchedule(job: Schedule, now: Date): Schedule | null {
  if (job.paused || job.time !== pad(now.getHours()) + ':' + pad(now.getMinutes())) return null
  const weekday = now.getDay()
  if (job.cadence === 'Weekdays' ? weekday === 0 || weekday === 6 : job.cadence !== 'Daily' && job.cadence !== days[weekday]) return null
  const lastDay = [now.getFullYear(), pad(now.getMonth() + 1), pad(now.getDate())].join('-')
  return job.lastDay === lastDay ? null : { ...job, lastDay, issue: '' }
}

export function scheduledAgent(job: Schedule): CrewMember {
  return { ...blankMember([], 'Claude'), id: job.id, role: 'Scheduled review', runner: 'claude', permissions: 'read' }
}

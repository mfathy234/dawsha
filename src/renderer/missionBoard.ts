import type { MissionView } from '../shared/missions'

export type TaskKey = 'queued' | 'work' | 'review' | 'done' | 'failed' | 'interrupted'

export interface MilestoneGroup {
  name: string
  indexes: number[]
  minutes: number
  segments: Record<'done' | 'review' | 'work' | 'failed', number>
}

export function taskKey(m: MissionView, i: number): TaskKey {
  const t = m.tasks[i]
  if (t.orphaned) return 'interrupted'
  if (t.state === 'done' || t.state === 'failed' || t.state === 'review') return t.state
  return t.active ? 'work' : 'queued'
}

export function openNeeds(m: MissionView, i: number): string[] {
  const done = new Set(m.plan.tasks.filter((_, n) => m.tasks[n].state === 'done').map(t => t.id))
  return m.plan.tasks[i].needs.filter(id => !done.has(id))
}

export function taskWord(m: MissionView, i: number): string {
  const key = taskKey(m, i)
  if (key !== 'queued') return { work: 'Working', review: 'In review', done: 'Done', failed: 'Failed', interrupted: 'Interrupted' }[key]
  if (m.status === 'draft') return 'Not started'
  return openNeeds(m, i).length ? 'Waiting' : 'Ready'
}

export function prerequisiteText(m: MissionView, i: number): string {
  const needs = m.plan.tasks[i].needs
  if (!needs.length) return 'No prerequisites'
  const open = openNeeds(m, i)
  if (!open.length) return 'After ' + needs.join(', ') + ', all done'
  return 'After ' + needs.join(', ') + (open.length < needs.length ? ', waiting for ' + open.join(', ') : '')
}

export function duration(minutes: number): string {
  if (minutes < 60) return minutes + ' min'
  const hours = minutes / 60
  return (Number.isInteger(hours) ? String(hours) : hours.toFixed(1)) + ' h'
}

export function milestones(m: MissionView): MilestoneGroup[] {
  const groups = new Map<string, MilestoneGroup>()
  m.plan.tasks.forEach((task, i) => {
    const group = groups.get(task.milestone) ??
      { name: task.milestone, indexes: [], minutes: 0, segments: { done: 0, review: 0, work: 0, failed: 0 } }
    groups.set(task.milestone, group)
    group.indexes.push(i)
    group.minutes += task.minutes
    const key = taskKey(m, i)
    if (key === 'done' || key === 'review' || key === 'work' || key === 'failed') group.segments[key]++
  })
  return [...groups.values()]
}

export function milestoneLabel(name: string): string {
  return name.replace(/^\s*\d+[.):]\s*/, '')
}

export function nextAction(m: MissionView): { text: string; bad: boolean } | null {
  const failed = m.plan.tasks.findIndex((_, i) => m.tasks[i].state === 'failed')
  if (failed >= 0) return { text: 'Paused after ' + m.plan.tasks[failed].id + ' failed. Retry it, or hand it to another worker.', bad: true }
  if (m.waiting) return { text: m.waiting, bad: false }
  if (m.status === 'draft') return { text: 'Waiting for your approval. No worker has started and nothing has left this machine.', bad: false }
  return null
}

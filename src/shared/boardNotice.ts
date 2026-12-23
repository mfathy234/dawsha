import { joinNames } from './reviewText'

export interface NoticeProject { name: string; notices: readonly string[] }
export interface FoldedNotices {
  /** "2 projects can't be read."; empty when no notice was about a missing permission. */
  lead: string
  /** "Customers needs Code read permission for pull requests and deployments." */
  detail: string
  /** Everything else, in its original words. */
  others: string[]
}

const MISSING = /^(.+?) unavailable\. Missing (.+?) permission\.?$/
const SECTION_WORD: Record<string, string> = { 'deployment repositories': 'deployments' }
const sectionWord = (section: string): string => SECTION_WORD[section.toLowerCase()] ?? section.toLowerCase()

/** Folds the repeated "X unavailable. Missing Y permission." lines into one sentence per kind of permission. */
export function foldNotices(projects: readonly NoticeProject[]): FoldedNotices {
  const groups = new Map<string, { permission: string; sections: string[]; names: string[] }>()
  const readable = new Set<string>()
  const others: string[] = []
  for (const project of projects) {
    const byPermission = new Map<string, string[]>()
    for (const notice of project.notices) {
      const missing = MISSING.exec(notice)
      if (!missing) { others.push(`${project.name}: ${notice}`); continue }
      const sections = byPermission.get(missing[2]) ?? []
      if (!sections.includes(sectionWord(missing[1]))) sections.push(sectionWord(missing[1]))
      byPermission.set(missing[2], sections)
    }
    for (const [permission, sections] of byPermission) {
      readable.add(project.name)
      const key = `${permission}|${sections.join(',')}`
      const group = groups.get(key) ?? { permission, sections, names: [] }
      group.names.push(project.name)
      groups.set(key, group)
    }
  }
  const detail = [...groups.values()].map(group =>
    `${joinNames(group.names)} ${group.names.length === 1 ? 'needs' : 'need'} ${group.permission} permission for ${joinNames(group.sections, 99)}.`).join(' ')
  const count = readable.size
  return { lead: count ? `${count} ${count === 1 ? 'project' : 'projects'} can't be read.` : '', detail, others }
}

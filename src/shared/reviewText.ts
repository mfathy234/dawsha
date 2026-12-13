import type { PipelineStatus, PullRequest, ReviewerVote } from './devops'

type Reviewer = PullRequest['reviewers'][number]

/** "Ana", "Ana and Ben", "Ana, Ben and Cy", or "Ana, Ben and 3 others" past `max` names. */
export function joinNames(names: readonly string[], max = 3): string {
  if (names.length === 0) return ''
  if (names.length === 1) return names[0]
  if (names.length > max) return `${names.slice(0, max - 1).join(', ')} and ${names.length - max + 1} others`
  return `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`
}

const VERB: Record<Exclude<ReviewerVote, 'waiting'>, string> = {
  approve: 'approved',
  requestChanges: 'asked for changes',
  comment: 'commented',
  waitingForAuthor: 'is waiting for the author'
}

/** One sentence about the reviewers, the way a teammate would say it. */
export function reviewerSentence(reviewers: readonly Reviewer[]): string {
  if (reviewers.length === 0) return 'No reviewers yet'
  const name = (reviewer: Reviewer): string => reviewer.isMe ? 'You' : reviewer.name || 'Someone'
  const parts: string[] = []
  for (const vote of ['requestChanges', 'approve', 'waitingForAuthor', 'comment'] as const) {
    const who = reviewers.filter(reviewer => reviewer.vote === vote).map(name)
    if (who.length) parts.push(`${joinNames(who)} ${VERB[vote]}`)
  }
  const waiting = reviewers.filter(reviewer => reviewer.vote === 'waiting')
  const others = waiting.filter(reviewer => !reviewer.isMe).map(name)
  if (waiting.some(reviewer => reviewer.isMe)) parts.unshift('Your review is requested')
  if (others.length) parts.push(`waiting on ${joinNames(others)}`)
  const sentence = parts.join(' · ')
  return sentence.charAt(0).toUpperCase() + sentence.slice(1)
}

export const PIPELINE_SENTENCE: Record<PipelineStatus, string> = {
  failed: 'The pipeline failed',
  passed: 'Checks passed',
  running: 'Checks are running',
  unknown: 'No pipeline has run'
}

/** Lines added and removed in a unified diff, not counting the file headers. */
export function diffStats(patch: string): { added: number; removed: number } {
  let added = 0
  let removed = 0
  for (const line of patch.split('\n')) {
    if (line.startsWith('+++') || line.startsWith('---')) continue
    if (line.startsWith('+')) added++
    else if (line.startsWith('-')) removed++
  }
  return { added, removed }
}

export function splitPath(path: string): { name: string; dir: string } {
  const at = path.lastIndexOf('/')
  return at < 0 ? { name: path, dir: '' } : { name: path.slice(at + 1), dir: path.slice(0, at) }
}

/** Up to two letters for an avatar: "Nader Moustafa" gives "NM", "octocat" gives "O". */
export function initials(name: string): string {
  const words = name.trim().split(/[\s._-]+/).filter(Boolean)
  if (words.length === 0) return '?'
  return (words.length === 1 ? words[0][0] : words[0][0] + words.at(-1)![0]).toUpperCase()
}

export const plural = (count: number, one: string, many = `${one}s`): string => `${count} ${count === 1 ? one : many}`

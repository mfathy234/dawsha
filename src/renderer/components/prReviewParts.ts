import type { ReviewComment } from '../../shared/devops'
import { ago } from '../../shared/fileActivity'
import { initials } from '../../shared/reviewText'
import { h } from '../dom'

/** Grey blocks in the shape of the review screen, shown while the pull request loads. */
export function reviewSkeleton(): HTMLElement {
  const bar = (width: string, extra = ''): HTMLElement => h('span', { class: `review-skel ${extra}`, style: `width:${width}` })
  const diffWidths = ['38%', '62%', '54%', '71%', '30%', '66%', '48%', '58%', '24%', '69%', '44%', '52%', '35%', '60%']
  return h('div', { class: 'review-skeleton', 'aria-busy': 'true' },
    h('span', { class: 'sr-only', role: 'status' }, 'Loading the pull request…'),
    h('div', { class: 'review-head', 'aria-hidden': 'true' }, bar('46%', 'title'), bar('34%'), bar('52%')),
    h('div', { class: 'review-columns', 'aria-hidden': 'true' },
      h('div', { class: 'review-files' }, bar('50%'), ...['72%', '58%', '80%', '64%', '70%', '52%'].map(width => bar(width, 'row'))),
      h('div', { class: 'review-main' }, h('div', { class: 'review-skel-diff' }, ...diffWidths.map(width => bar(width, 'line'))))))
}

export function avatar(name: string): HTMLElement {
  return h('span', { class: 'review-avatar', 'aria-hidden': 'true' }, initials(name || '?'))
}

/** One comment the way a chat shows it: who, when, what. */
export function commentRow(comment: ReviewComment): HTMLElement {
  const at = Date.parse(comment.date)
  return h('div', { class: 'review-comment' },
    avatar(comment.author),
    h('div', { class: 'review-comment-body' },
      h('div', { class: 'review-comment-head' },
        h('strong', { dir: 'auto' }, comment.author || 'Someone'),
        Number.isFinite(at) ? h('time', { dateTime: comment.date, title: new Date(at).toLocaleString() }, ago(at)) : null),
      h('p', { dir: 'auto' }, comment.text)))
}

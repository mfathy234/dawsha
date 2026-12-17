import { formatClock } from '../../shared/timeline'
import type { LineBlame } from '../../shared/fileActivity'
import type { AgentFileTouch } from '../../shared/codeNavExtras'
import { agentMark } from '../components/agentMark'
import { icon } from '../dom'
import { ICONS } from '../icons'
import type { DraftComment, ReviewAnnotations } from './editorApi'
import { lineSpan, type Hunk } from './changeHunks'
import { touchText } from './lineTouch'

/** The review, blame, touch and change marks as plain DOM, so every editor draws them the same way. */
export function addMarkEl(line: number): HTMLElement {
  const mark = document.createElement('span')
  mark.className = 'cm-review-add'
  mark.textContent = '+'
  mark.title = 'Add a review comment on this line'
  mark.setAttribute('role', 'button')
  mark.setAttribute('aria-label', `Add a review comment on line ${line}`)
  return mark
}

export function blameMarkEl(blame: LineBlame): HTMLElement {
  const mark = document.createElement('span')
  mark.className = 'cm-blame-mark'
  const agent = blame.agent
  const logo = agent === 'claude' || agent === 'codex' || agent === 'agy' ? agentMark(agent) : null
  if (logo) mark.append(logo)
  else mark.textContent = blame.label.trim().slice(0, 1).toUpperCase() || '?'
  const when = blame.at > 0 ? ` at ${formatClock(blame.at)}` : ''
  const text = `${blame.label}${blame.task ? `: ${blame.task}` : ''}${when}`
  mark.title = blame.exact ? text : `About: ${text}`
  mark.setAttribute('aria-label', blame.exact ? `Written by ${text}` : `About, written by ${text}`)
  mark.classList.toggle('estimated', !blame.exact)
  return mark
}

export function touchMarkEl(touch: AgentFileTouch): HTMLElement {
  const text = touchText(touch)
  const mark = document.createElement('span')
  mark.className = `cm-touch-mark${text.guess ? ' guess' : ''}`
  mark.setAttribute('role', 'button')
  mark.title = text.title
  mark.setAttribute('aria-label', `${text.title} Open the session.`)
  const logo = agentMark(touch.agent)
  if (logo) mark.append(logo)
  else mark.textContent = touch.agent.slice(0, 1).toUpperCase()
  return mark
}

export function hunkButtonEl(hunk: Hunk): HTMLElement {
  const button = document.createElement('span')
  button.className = 'cm-hunk-btn'
  button.setAttribute('role', 'button')
  button.setAttribute('aria-haspopup', 'menu')
  button.setAttribute('aria-label', `Actions for the change at ${lineSpan(hunk)}`)
  button.title = `Stage or revert this change (${lineSpan(hunk)})`
  button.append(icon(ICONS.more))
  return button
}

export const commentLineLabel = (comment: DraftComment): string => (comment.endLine ? `lines ${comment.line} to ${comment.endLine}` : `line ${comment.line}`)

/** A review comment under its line: the text with Edit and Delete, or the box it is typed in. */
export function commentBoxEl(comment: DraftComment, hooks: ReviewAnnotations): HTMLElement {
  const box = document.createElement('div')
  box.className = 'cm-review-comment'
  box.dataset.commentId = comment.id
  const button = (label: string, run: () => void, extra = ''): HTMLButtonElement => {
    const el = document.createElement('button')
    el.type = 'button'
    el.className = `btn small ${extra}`.trim()
    el.textContent = label
    el.addEventListener('click', run)
    return el
  }
  if (comment.editing) {
    const field = document.createElement('textarea')
    field.className = 'cm-review-input'
    field.rows = 2
    field.value = comment.text
    field.placeholder = `Comment on ${commentLineLabel(comment)}`
    field.setAttribute('aria-label', `Comment on ${commentLineLabel(comment)}`)
    const save = (): void => hooks.onSave(comment.id, field.value)
    field.addEventListener('keydown', (event) => {
      event.stopPropagation()
      if (event.key === 'Escape') {
        event.preventDefault()
        hooks.onCancel(comment.id)
      } else if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
        event.preventDefault()
        save()
      }
    })
    const actions = document.createElement('div')
    actions.className = 'cm-review-actions'
    actions.append(button('Save comment', save), button('Cancel', () => hooks.onCancel(comment.id)))
    box.append(field, actions)
    queueMicrotask(() => field.focus())
    return box
  }
  const text = document.createElement('div')
  text.className = 'cm-review-text'
  text.textContent = comment.text
  text.dir = 'auto'
  const actions = document.createElement('div')
  actions.className = 'cm-review-actions'
  box.classList.toggle('sent', comment.status === 'sent')
  if (comment.status === 'sent') {
    const sent = document.createElement('div')
    sent.className = 'cm-review-sent'
    sent.textContent = 'Sent'
    box.append(text, sent)
    return box
  }
  box.append(text)
  actions.append(button('Edit', () => hooks.onEdit(comment.id)), button('Delete', () => hooks.onDelete(comment.id)))
  box.append(actions)
  return box
}

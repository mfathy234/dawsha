import { parseUnifiedDiff, type DiffLine } from '../../shared/diffView'
import { actionableThread, providerLabel, REQUEST_CHANGES_TEXT, voteLabel, type DevopsAction, type LineAnchor, type Pipeline, type PrRef, type PullRequestDetail, type ReviewThread, type ReviewVote } from '../../shared/devops'
import { isAzurePr } from '../../shared/prWatch'
import { openSettings, showView } from '../actions'
import { api } from '../api'
import { devops, unwrap } from '../devops/client'
import { deliveryButton, pipelineText } from '../devops/deliveryFeed'
import { markCommentsReviewed } from '../devops/reviewedComments'
import { startFromReviewThread } from '../devops/sessions'
import { h } from '../dom'
import { isOverlayOpen } from '../overlayOpen'
import type { AppState } from '../state'
import { confirmDialog } from './dialogs'
import './prReviewView.css'

type Route = NonNullable<AppState['pullRequestReview']>
type DraftTarget = { kind: 'overall' } | { kind: 'line'; anchor: LineAnchor } | { kind: 'reply'; thread: ReviewThread }
type Draft = { target: DraftTarget; text: string; headSha?: string }
const overall: DraftTarget = { kind: 'overall' }
const targetKey = (target: DraftTarget): string => target.kind === 'overall' ? 'overall' : target.kind === 'reply'
  ? `reply:${target.thread.id}` : JSON.stringify([target.anchor.path, target.anchor.side, target.anchor.line])
const voteClass = { approve: 'delivery-passed', requestChanges: 'delivery-failed', waiting: 'delivery-attention', waitingForAuthor: 'delivery-attention', comment: '' }
const position = (anchor: LineAnchor | null): string => anchor ? `${anchor.path}:${anchor.line}` : 'Overall discussion'

export class PrReviewViewComponent {
  readonly el = h('main', { class: 'delivery-view review-view', 'aria-label': 'Pull request review', hidden: true })
  private readonly title = h('h1', { tabindex: '-1' }, 'Pull request review')
  private readonly content = h('div', { class: 'review-content' })
  private readonly back = deliveryButton('Back', () => showView(this.route?.returnView ?? 'work'))
  private route: Route | null = null
  private pr: PullRequestDetail | null = null
  private selected = ''
  private threadId = ''
  private collapsed = new Set<string>()
  private readonly draftSets = new Map<string, Map<string, Draft>>()
  private composer: Draft | null = null
  private busy = false
  private error = ''
  private loaded = false
  private requestNumber = 0

  constructor() {
    this.el.append(h('header', { class: 'delivery-header' }, this.title, this.back), this.content)
    this.el.addEventListener('keydown', event => this.keys(event))
  }

  update(state: AppState): void {
    this.el.hidden = state.view !== 'pr-review'
    if (this.el.hidden || !state.pullRequestReview || this.route === state.pullRequestReview) return
    this.route = state.pullRequestReview
    this.pr = null
    this.selected = ''
    this.threadId = ''
    this.collapsed.clear()
    this.composer = null
    this.error = ''
    this.busy = false
    this.loaded = false
    this.el.scrollTop = 0
    this.back.textContent = this.route.returnView === 'brief' ? 'Back to pull requests' : this.route.returnView === 'grid' ? 'Back to Sessions' : 'Back to Work'
    this.render()
    this.title.focus({ preventScroll: true })
    void this.load(this.route)
  }

  private async load(route: Route, refresh?: 'threads' | 'review'): Promise<void> {
    const request = ++this.requestNumber
    try {
      const existing = this.pr
      let pr: PullRequestDetail
      if (refresh === 'threads' && existing) {
        const threads = await unwrap(devops().reviewThreads(route.ref))
        const count = (entries: ReviewThread[]): number => entries.reduce((total, thread) => total + thread.comments.length, 0)
        pr = { ...existing, threads, newComments: Math.max(0, existing.newComments + count(threads) - count(existing.threads)) }
      } else {
        pr = await unwrap(devops().pullRequest(route.ref, refresh !== 'review'))
        if (refresh === 'review' && existing) {
          pr = pr.headSha === existing.headSha ? { ...pr, files: existing.files } : await unwrap(devops().pullRequest(route.ref))
        }
      }
      if (request !== this.requestNumber || this.route !== route) return
      if (!this.loaded) this.collapsed = new Set(pr.threads.filter(thread => thread.resolved).map(thread => thread.id))
      this.pr = pr
      if (!this.el.hidden) markCommentsReviewed(pr)
      if (!pr.files.some(file => file.path === this.selected)) this.selected = pr.files[0]?.path ?? ''
    } catch (error) {
      if (request === this.requestNumber && this.route === route) this.error = (error as Error).message
    } finally {
      if (request === this.requestNumber && this.route === route) {
        this.loaded = true
        this.render()
      }
    }
  }

  private drafts(ref: PrRef = this.route!.ref): Map<string, Draft> {
    const key = JSON.stringify(ref)
    let drafts = this.draftSets.get(key)
    if (!drafts) {
      drafts = new Map()
      this.draftSets.set(key, drafts)
    }
    return drafts
  }

  private render(): void {
    const pr = this.pr
    if (!pr) {
      this.content.replaceChildren(h('div', { class: 'review-head' },
        h('p', { role: this.error ? 'alert' : 'status' }, this.error || 'Loading pull request…'),
        this.error ? deliveryButton('Connected accounts', () => openSettings('connected-accounts')) : null,
        this.error && this.route?.externalUrl ? this.browser(this.route.externalUrl) : null))
      return
    }
    this.content.replaceChildren(
      this.header(pr),
      h('div', { class: 'review-columns' }, this.files(pr), this.diff(pr), this.summary(pr)))
  }

  private browser(url: string): HTMLElement | null {
    return /^https:\/\//i.test(url) ? deliveryButton('Open in browser', () => void api.openExternal(url)) : null
  }

  private button(label: string, run: () => void, primary = false): HTMLButtonElement {
    const button = deliveryButton(label, run, primary)
    button.disabled = this.busy
    return button
  }

  private header(pr: PullRequestDetail): HTMLElement {
    const name = providerLabel(isAzurePr(pr.url) ? 'azure' : 'github')
    return h('section', { class: 'review-head' },
      h('div', { class: 'delivery-meta' }, `PR #${pr.id}`, h('span', { class: 'delivery-source' }, name)),
      h('h2', {}, pr.title),
      h('div', { class: 'delivery-meta' }, h('code', {}, pr.branch), 'into', h('code', {}, pr.target), pr.author ? `Opened by ${pr.author}` : null),
      h('div', { class: 'review-votes delivery-meta' }, h('span', {}, 'Pipeline ', pipelineText(pr.pipeline)),
        ...pr.reviewers.map(reviewer => h('span', {}, reviewer.name, ' / ', h('span', { class: voteClass[reviewer.vote] }, voteLabel[reviewer.vote])))),
      h('div', { class: 'delivery-actions' }, this.button('Approve', () => void this.submit('approve'), true),
        this.button('Request changes', () => void this.submit('requestChanges')), this.button('Comment', () => this.compose(overall)), this.browser(pr.url)),
      h('div', { class: 'delivery-keys' }, ...[['n', 'Next thread'], ['p', 'Previous thread'], ['c', 'Comment'], ['a', 'Approve']]
        .map(([key, label]) => h('span', {}, h('kbd', {}, key), label))),
      this.error ? h('p', { class: 'field-error', role: 'alert' }, this.error) : null,
      ...(pr.notices ?? []).map(notice => h('p', { class: 'delivery-meta', role: 'status' }, notice)),
      this.busy ? h('p', { class: 'delivery-meta', role: 'status' }, 'Updating the pull request…') : null)
  }

  private files(pr: PullRequestDetail): HTMLElement {
    return h('nav', { class: 'review-files', 'aria-label': 'Changed files' },
      h('h3', {}, 'Changed files ', h('span', { class: 'delivery-meta' }, String(pr.files.length))),
      ...pr.files.map(file => {
        const count = pr.threads.filter(thread => !thread.resolved && thread.anchor?.path === file.path).length
        return h('button', { type: 'button', class: 'inbox-row review-file', title: file.path,
          'aria-pressed': String(file.path === this.selected), onClick: () => {
            this.selected = file.path
            this.render()
            this.el.querySelector<HTMLElement>('.review-file[aria-pressed="true"]')?.focus({ preventScroll: true })
          } },
        h('span', {}, file.path.split('/').at(-1)), h('span', { class: 'delivery-meta' }, `${count} open ${count === 1 ? 'thread' : 'threads'}`))
      }))
  }

  private diff(pr: PullRequestDetail): HTMLElement {
    const file = pr.files.find(file => file.path === this.selected)
    const region = h('section', { class: 'review-diff', 'aria-label': 'Unified diff' },
      h('h3', { class: 'review-diff-title' }, file?.path ?? 'No changed files'))
    if (!file) return region
    const threads = pr.threads.filter(thread => !thread.outdated && thread.anchor?.path === file.path)
    const rendered = new Set<string>()
    const hunks = parseUnifiedDiff(file.patch)
    if (!hunks.length) region.append(h('p', { class: 'review-placeholder delivery-meta' },
      file.tooLarge ? 'This file is too large to show.' : 'A text diff is unavailable for this file.'))
    for (const hunk of hunks) {
      region.append(h('div', { class: 'review-hunk' }, h('code', {}, `@@ -${hunk.oldStart},${hunk.oldCount} +${hunk.newStart},${hunk.newCount} @@`)))
      for (const line of hunk.lines) {
        const anchor = this.lineAnchor(file.path, line)
        region.append(this.diffLine(line, anchor))
        for (const thread of threads) {
          if (!thread.anchor || rendered.has(thread.id)) continue
          const number = thread.anchor.side === 'LEFT' ? line.oldNo : line.newNo
          if (thread.anchor.line !== number) continue
          region.append(this.thread(thread))
          rendered.add(thread.id)
        }
        if (!anchor) continue
        const target: DraftTarget = { kind: 'line', anchor }
        const key = targetKey(target)
        const saved = this.drafts().get(key)
        const draft = saved?.headSha === pr.headSha ? saved : undefined
        if (draft || this.composer && targetKey(this.composer.target) === key) {
          region.append(h('div', { class: 'review-thread' },
            draft ? this.savedDraft(draft) : null, this.form(target, `Comment on line ${anchor.line}`)))
        }
      }
    }
    for (const thread of threads) if (!rendered.has(thread.id)) region.append(this.thread(thread))
    return region
  }

  private lineAnchor(path: string, line: DiffLine): LineAnchor | null {
    if (line.kind === 'add' && line.newNo !== null) return { path, side: 'RIGHT', line: line.newNo }
    if (line.kind === 'del' && line.oldNo !== null) return { path, side: 'LEFT', line: line.oldNo }
    return null
  }

  private diffLine(line: DiffLine, anchor: LineAnchor | null): HTMLElement {
    return h('div', { class: `review-line ${line.kind}` },
      anchor ? h('button', { type: 'button', class: 'review-line-add', disabled: this.busy,
        'aria-label': `Add comment on ${anchor.side === 'LEFT' ? 'removed ' : ''}line ${anchor.line}`,
        onClick: () => this.compose({ kind: 'line', anchor }) }, '+') : h('span', {}),
      h('span', { class: 'review-line-no' }, line.oldNo === null ? '' : String(line.oldNo)),
      h('span', { class: 'review-line-no' }, line.newNo === null ? '' : String(line.newNo)),
      h('span', { class: 'review-line-mark', 'aria-hidden': 'true' }, line.kind === 'add' ? '+' : line.kind === 'del' ? '−' : ''), h('code', {}, line.text))
  }

  private thread(thread: ReviewThread): HTMLElement {
    const label = thread.resolved ? 'Resolved thread' : 'Open thread'
    const collapsed = this.collapsed.has(thread.id)
    const first = thread.comments[0]
    const target: DraftTarget = { kind: 'reply', thread }
    const draft = this.drafts().get(targetKey(target))
    const canAct = actionableThread(isAzurePr(this.pr?.url ?? '') ? 'azure' : 'github', thread.id)
    return h('article', { class: 'review-thread', 'data-review-thread': thread.id },
      h('button', { class: 'review-thread-toggle btn ghost small', type: 'button', 'aria-expanded': String(!collapsed), onClick: () => {
        if (collapsed) this.collapsed.delete(thread.id)
        else this.collapsed.add(thread.id)
        this.threadId = thread.id
        this.render()
        this.focusThread()
      } }, h('strong', {}, first?.author || 'Discussion'), h('span', { class: thread.resolved ? 'delivery-passed' : 'delivery-meta' }, label),
      thread.outdated ? h('span', { class: 'delivery-meta' }, `Outdated · ${position(thread.anchor)}`)
        : thread.anchor ? h('span', { class: 'delivery-meta' }, `Line ${thread.anchor.line}`) : null),
      !collapsed ? h('div', { class: 'review-discussion' },
        ...thread.comments.map((comment, index) => h('div', { class: index ? 'review-reply' : 'review-first-comment' },
          index ? h('strong', {}, comment.author) : null, h('p', {}, comment.text))),
        draft ? this.savedDraft(draft) : null,
        canAct ? h('div', { class: 'delivery-actions' }, this.button('Reply', () => this.compose(target)),
          !thread.resolved ? this.button('Resolve', () => void this.resolve(thread)) : null,
          this.button('Ask an agent to fix this', () => { if (this.route && this.pr) void startFromReviewThread(this.route.ref, this.pr, thread) })) : null,
        this.form(target, `Reply to ${first?.author || 'thread'}`)) : null)
  }

  private unplacedDrafts(pr: PullRequestDetail): Draft[] {
    const files = new Map(pr.files.map(file => [file.path, file]))
    const anchors = new Map<string, Set<string>>()
    return [...this.drafts().values()].filter(draft => {
      if (draft.target.kind !== 'line') return false
      if (draft.headSha !== pr.headSha) return true
      const { path } = draft.target.anchor
      const file = files.get(path)
      if (!file) return true
      if (!anchors.has(path)) {
        const keys = parseUnifiedDiff(file.patch).flatMap(hunk => hunk.lines.flatMap(line => {
          const anchor = this.lineAnchor(path, line)
          return anchor ? [targetKey({ kind: 'line', anchor })] : []
        }))
        anchors.set(path, new Set(keys))
      }
      return !anchors.get(path)?.has(targetKey(draft.target))
    })
  }

  private summary(pr: PullRequestDetail): HTMLElement {
    const drafts = this.drafts()
    const count = drafts.size
    const general = pr.threads.filter(thread => thread.outdated || !thread.anchor || !pr.files.some(file => file.path === thread.anchor?.path))
    const unplaced = this.unplacedDrafts(pr)
    const draft = drafts.get('overall')
    const submit = this.button('Submit review', () => void this.submit('comment'))
    submit.disabled = this.busy || count === 0
    return h('aside', { class: 'review-summary', 'aria-label': 'Review summary' },
      h('h3', {}, 'Review summary'),
      h('div', { class: 'delivery-meta' }, 'Overall and outdated threads'),
      ...general.map(thread => this.thread(thread)),
      !general.length ? h('p', { class: 'delivery-meta' }, 'No overall comments yet.') : null,
      unplaced.length ? h('section', { class: 'review-unplaced', 'aria-label': 'Unplaced line drafts', tabindex: '-1' },
        h('h3', {}, 'Unplaced line drafts'), ...unplaced.map(draft => this.savedDraft(draft, true))) : null,
      draft ? this.savedDraft(draft) : null,
      this.form(overall, 'Overall comment'),
      h('div', { class: 'review-submit delivery-actions' }, h('span', { class: 'delivery-meta', role: 'status' }, `${count} pending ${count === 1 ? 'comment' : 'comments'}`), submit),
      pr.pipelines.length ? h('section', { class: 'review-pipelines', 'aria-label': 'Pipelines' },
        h('h3', {}, 'Pipelines'), ...pr.pipelines.map(pipeline => h('div', { class: 'review-pipeline' },
          h('span', {}, pipeline.name), pipelineText(pipeline.status),
          pipeline.rerunnable ? this.button('Rerun pipeline', () => void this.rerun(pipeline)) : null))) : null)
  }

  private savedDraft(draft: Draft, unplaced = false): HTMLElement {
    const label = unplaced && draft.target.kind === 'line' ? position(draft.target.anchor) : 'Draft comment'
    return h('div', { class: 'review-draft' }, h('span', { class: 'delivery-meta' }, label), h('p', {}, draft.text),
      h('div', { class: 'delivery-actions' }, unplaced ? null : this.button('Edit draft', () => this.compose(draft.target)),
        this.button('Discard draft', () => {
          this.drafts().delete(targetKey(draft.target))
          if (this.composer && targetKey(this.composer.target) === targetKey(draft.target)) this.composer = null
          this.render()
        })))
  }

  private compose(target: DraftTarget): void {
    if (this.busy) return
    const key = targetKey(target)
    if (this.composer && targetKey(this.composer.target) !== key && this.composer.text.trim()) {
      this.error = 'Save or cancel the open draft before starting another.'
      this.render()
      this.el.querySelector<HTMLTextAreaElement>('.review-form textarea')?.focus()
      return
    }
    this.error = ''
    const text = this.composer?.text || this.drafts().get(key)?.text || ''
    this.composer = { target, text, headSha: target.kind === 'line' ? this.pr?.headSha : undefined }
    if (target.kind === 'reply') this.collapsed.delete(target.thread.id)
    this.render()
    this.el.querySelector<HTMLTextAreaElement>('.review-form textarea')?.focus()
  }

  private form(target: DraftTarget, label: string): HTMLElement | null {
    const composer = this.composer
    if (!composer || targetKey(composer.target) !== targetKey(target)) return null
    const input = h('textarea', { class: 'text-input', rows: '3', maxlength: '32000', 'aria-label': label, disabled: this.busy })
    input.value = composer.text
    input.addEventListener('input', () => { composer.text = input.value; input.setCustomValidity('') })
    return h('div', { class: 'review-form' }, h('label', {}, label, input),
      h('div', { class: 'delivery-actions' },
        this.button(target.kind === 'reply' ? 'Save reply draft' : 'Save draft', () => {
          const text = input.value.trim()
          if (!text) { input.setCustomValidity('Enter a comment before saving.'); input.reportValidity(); return }
          this.drafts().set(targetKey(target), { ...composer, text })
          this.composer = null
          this.render()
        }),
        this.button('Cancel', () => { this.composer = null; this.render() })))
  }

  private async confirm(title: string, body: string, confirmLabel: string, run: (route: Route) => Promise<void>, refresh: 'threads' | 'review' = 'review'): Promise<void> {
    if (!this.route || this.busy) return
    const route = this.route
    this.busy = true
    const [summary, ...details] = body.split('\n')
    const accepted = await confirmDialog({ title, body: summary, confirmLabel, danger: false,
      content: details.length ? h('p', { class: 'review-confirm-detail' }, details.join('\n')) : undefined })
    if (this.route !== route) return
    if (!accepted) { this.busy = false; return }
    this.error = ''
    this.render()
    try {
      await run(route)
    } catch (error) {
      if (this.route === route) this.error = (error as Error).message
    } finally {
      if (this.route === route) {
        this.busy = false
        await this.load(route, refresh)
      }
    }
  }

  private async resolve(thread: ReviewThread): Promise<void> {
    const pr = this.pr
    if (!pr) return
    await this.confirm(`Resolve thread on PR #${pr.id}?`,
      `${pr.title}\nThread ${thread.id} · ${position(thread.anchor)}\n${thread.comments[0]?.text ?? ''}`,
      'Resolve thread', async route => { await unwrap(devops().act(route.ref, { type: 'resolve', threadId: thread.id })) }, 'threads')
  }

  private async rerun(pipeline: Pipeline): Promise<void> {
    const pr = this.pr
    if (!pr) return
    await this.confirm(`Rerun ${pipeline.name}?`, `Pipeline ${pipeline.id} for PR #${pr.id} · ${pr.title}`, 'Rerun pipeline',
      async route => { await unwrap(devops().act(route.ref, { type: 'rerun', pipelineId: pipeline.id })) })
  }

  private async submit(vote: ReviewVote): Promise<void> {
    const pr = this.pr
    if (!pr || this.busy) return
    if (this.composer?.text.trim()) {
      this.error = 'Save or cancel the open draft before submitting.'
      this.render()
      return
    }
    const drafts = [...this.drafts().values()]
    if (this.unplacedDrafts(pr).length) {
      this.error = 'Discard the unplaced line drafts in the review summary before submitting.'
      this.render()
      this.el.querySelector<HTMLElement>('.review-unplaced')?.focus()
      return
    }
    const onlyReplies = drafts.length > 0 && drafts.every(draft => draft.target.kind === 'reply')
    if (vote === 'requestChanges' && !isAzurePr(pr.url) && (!drafts.length || onlyReplies)) {
      this.error = REQUEST_CHANGES_TEXT
      this.render()
      this.title.focus({ preventScroll: true })
      return
    }
    const label = vote === 'approve' ? 'Approve' : vote === 'requestChanges' ? 'Request changes' : 'Submit review'
    if (!drafts.length && vote === 'comment') return
    const details = drafts.map(draft => {
      const location = draft.target.kind === 'reply' ? `Reply to thread ${draft.target.thread.id} · ${position(draft.target.thread.anchor)}`
        : draft.target.kind === 'line' ? position(draft.target.anchor) : 'Overall comment'
      return `${location}\n${draft.text.length > 240 ? draft.text.slice(0, 240) + '…' : draft.text}`
    })
    await this.confirm(`${label} for PR #${pr.id}?`, [pr.title, ...details].join('\n'), label, async route => {
      const retained = this.drafts(route.ref)
      const lines = drafts.flatMap(draft => draft.target.kind === 'line' ? [{ ...draft.target.anchor, text: draft.text }] : [])
      const text = retained.get('overall')?.text ?? ''
      if (isAzurePr(pr.url)) {
        for (const draft of drafts) {
          if (draft.target.kind === 'reply') continue
          const comments = draft.target.kind === 'line' ? [{ ...draft.target.anchor, text: draft.text }] : []
          await unwrap(devops().act(route.ref, { type: 'review', vote: 'comment',
            text: draft.target.kind === 'overall' ? draft.text : '', comments, headSha: pr.headSha || undefined }))
          retained.delete(targetKey(draft.target))
        }
        if (vote !== 'comment') await unwrap(devops().act(route.ref, { type: 'review', vote, text: '', comments: [] }))
      } else if (lines.length || text || vote !== 'comment') {
        const action: DevopsAction = { type: 'review', vote, text, comments: lines, headSha: pr.headSha || undefined }
        await unwrap(devops().act(route.ref, action))
        for (const draft of drafts) if (draft.target.kind !== 'reply') retained.delete(targetKey(draft.target))
      }
      for (const draft of drafts) {
        if (draft.target.kind !== 'reply') continue
        await unwrap(devops().act(route.ref, { type: 'reply', threadId: draft.target.thread.id, text: draft.text }))
        retained.delete(targetKey(draft.target))
      }
    }, vote === 'comment' && onlyReplies ? 'threads' : 'review')
  }

  private focusThread(): void {
    const thread = [...this.el.querySelectorAll<HTMLElement>('[data-review-thread]')].find(element => element.dataset.reviewThread === this.threadId)
    thread?.querySelector<HTMLElement>('.review-thread-toggle')?.focus({ preventScroll: true })
    thread?.scrollIntoView({ block: 'nearest' })
  }

  private keys(event: KeyboardEvent): void {
    if (!this.pr || this.busy || isOverlayOpen() || event.altKey || event.metaKey || event.ctrlKey || (event.target as HTMLElement).matches('input, textarea, select, [contenteditable]')) return
    if (event.key === 'a' || event.key === 'c') {
      event.preventDefault()
      if (event.key === 'a') void this.submit('approve')
      else this.compose(overall)
      return
    }
    if (event.key !== 'n' && event.key !== 'p') return
    const files = this.pr.files.map(file => file.path)
    const threads = [...this.pr.threads].sort((a, b) => files.indexOf(a.anchor?.path ?? '') - files.indexOf(b.anchor?.path ?? '')
      || (a.anchor?.line ?? 0) - (b.anchor?.line ?? 0))
    if (!threads.length) return
    event.preventDefault()
    const current = threads.findIndex(thread => thread.id === this.threadId)
    const step = event.key === 'n' ? 1 : -1
    const index = current < 0 ? (step === 1 ? 0 : threads.length - 1) : (current + step + threads.length) % threads.length
    const thread = threads[index]
    if (thread.anchor && files.includes(thread.anchor.path)) this.selected = thread.anchor.path
    this.threadId = thread.id
    this.collapsed.delete(thread.id)
    this.render()
    this.focusThread()
  }
}

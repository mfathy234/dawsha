import { parseUnifiedDiff, splitRows, type DiffLine, type SplitRow } from '../../shared/diffView'
import { actionableThread, providerLabel, REQUEST_CHANGES_TEXT, voteLabel, type DevopsAction, type LineAnchor, type Pipeline, type PrRef, type PullRequestDetail, type ReviewThread, type ReviewVote } from '../../shared/devops'
import { isAzurePr } from '../../shared/prWatch'
import { openSettings, showView } from '../actions'
import { api } from '../api'
import { devops, unwrap } from '../devops/client'
import { deliveryButton } from '../devops/deliveryFeed'
import { markCommentsReviewed } from '../devops/reviewedComments'
import { sessionForPullRequest, startFromPullRequest, startFromReviewThread } from '../devops/sessions'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { diffStats, PIPELINE_SENTENCE, plural, reviewerSentence, splitPath } from '../../shared/reviewText'
import { commentRow, reviewSkeleton } from './prReviewParts'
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
const position = (anchor: LineAnchor | null): string => anchor ? `${anchor.path}:${anchor.line}` : 'the whole pull request'
const SPLIT_KEY = 'dawsha.review.split'
const BACK_LABEL = { brief: 'Board', grid: 'Sessions', work: 'Work' } as const

export class PrReviewViewComponent {
  readonly el = h('main', { class: 'delivery-view review-view', 'aria-label': 'Pull request review', hidden: true })
  private readonly title = h('h1', { class: 'review-title', tabindex: '-1', dir: 'auto' }, 'Pull request')
  private readonly content = h('div', { class: 'review-content' })
  private readonly back = h('button', { type: 'button', class: 'btn ghost small review-back', id: 'review-back', onClick: () => showView(this.route?.returnView ?? 'work') })
  private route: Route | null = null
  private pr: PullRequestDetail | null = null
  private selected = ''
  private split = localStorage.getItem(SPLIT_KEY) === '1'
  private threadId = ''
  private collapsed = new Set<string>()
  private readonly draftSets = new Map<string, Map<string, Draft>>()
  private composer: Draft | null = null
  private busy = false
  private error = ''
  private loaded = false
  private requestNumber = 0

  constructor() {
    this.el.append(this.content)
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
    const backTo = BACK_LABEL[this.route.returnView as keyof typeof BACK_LABEL] ?? 'Work'
    this.back.replaceChildren(icon(ICONS.chevronLeft), h('span', {}, backTo))
    this.back.setAttribute('aria-label', `Back to ${backTo}`)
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
        const first = !this.loaded
        this.loaded = true
        this.render()
        if (first && !this.el.hidden && !isOverlayOpen()) this.title.focus({ preventScroll: true })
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
      this.content.replaceChildren(this.error ? this.failed(this.error) : reviewSkeleton())
      return
    }
    this.content.replaceChildren(
      this.header(pr),
      h('div', { class: 'review-columns' }, this.files(pr),
        h('div', { class: 'review-main' }, this.conversation(pr), this.diff(pr), this.draftBar())))
  }

  private failed(message: string): HTMLElement {
    this.title.textContent = "This pull request didn't open"
    return h('div', { class: 'review-failed' },
      h('div', { class: 'review-topline' }, this.back),
      h('div', { class: 'review-failed-body' }, this.title,
        h('p', { role: 'alert' }, message),
        h('div', { class: 'delivery-actions' }, deliveryButton('Connected accounts', () => openSettings('connected-accounts')),
          this.route?.externalUrl ? this.browser(this.route.externalUrl) : null)))
  }

  private sessionButton(pr: PullRequestDetail): HTMLElement | null {
    const ref = this.route?.ref
    if (!ref) return null
    return deliveryButton(sessionForPullRequest(ref) ? 'Go to session' : 'Start a session on this', () => void startFromPullRequest(ref, pr))
  }

  private browser(url: string): HTMLElement | null {
    return /^https:\/\//i.test(url) ? deliveryButton('Open in browser', () => void api.openExternal(url)) : null
  }

  private button(label: string, run: () => void, primary = false, title?: string): HTMLButtonElement {
    const button = deliveryButton(label, run, primary)
    button.disabled = this.busy
    if (title) button.title = title
    return button
  }

  private header(pr: PullRequestDetail): HTMLElement {
    const provider = providerLabel(isAzurePr(pr.url) ? 'azure' : 'github')
    const drafts = this.drafts().size
    this.title.textContent = pr.title
    return h('section', { class: 'review-head' },
      h('div', { class: 'review-topline' }, this.back,
        h('div', { class: 'review-actions' }, this.sessionButton(pr), this.browser(pr.url),
          this.button('Comment', () => this.compose(overall), false, 'Comment on the whole pull request (C)'),
          this.button('Request changes', () => void this.submit('requestChanges')),
          drafts ? null : this.button('Approve', () => void this.submit('approve'), true, 'Approve (A)'))),
      this.title,
      h('p', { class: 'review-byline' },
        h('span', { dir: 'auto' }, pr.author || 'Someone'), ' wants to merge ', h('code', {}, pr.branch), ' into ', h('code', {}, pr.target),
        h('span', { class: 'review-dim' }, ` · #${pr.id} on ${provider}`)),
      h('p', { class: 'review-status review-votes' },
        h('span', { class: `review-pipeline-state delivery-${pr.pipeline}` }, PIPELINE_SENTENCE[pr.pipeline]),
        h('span', { dir: 'auto' }, reviewerSentence(pr.reviewers))),
      this.error ? h('p', { class: 'field-error', role: 'alert' }, this.error) : null,
      ...(pr.notices ?? []).map(notice => h('p', { class: 'review-dim', role: 'status' }, notice)),
      this.busy ? h('p', { class: 'review-dim', role: 'status' }, 'Sending to the pull request…') : null)
  }

  private files(pr: PullRequestDetail): HTMLElement {
    return h('nav', { class: 'review-files', 'aria-label': 'Changed files' },
      h('h3', {}, pr.files.length ? plural(pr.files.length, 'file') + ' changed' : 'No files changed'),
      ...pr.files.map(file => {
        const open = pr.threads.filter(thread => !thread.resolved && thread.anchor?.path === file.path).length
        const { name, dir } = splitPath(file.path)
        const { added, removed } = diffStats(file.patch)
        return h('button', { type: 'button', class: 'review-file', title: file.path,
          'aria-pressed': String(file.path === this.selected), onClick: () => {
            this.selected = file.path
            this.render()
            this.el.querySelector<HTMLElement>('.review-file[aria-pressed="true"]')?.focus({ preventScroll: true })
            this.el.querySelector('.review-main')?.scrollTo({ top: 0 })
          } },
        h('span', { class: 'review-file-name', dir: 'auto' }, name),
        h('span', { class: 'review-file-dir', dir: 'auto' }, dir),
        h('span', { class: 'review-file-stats' },
          open ? h('span', { class: 'review-file-open' }, plural(open, 'comment')) : null,
          added ? h('span', { class: 'review-add' }, `+${added}`) : null,
          removed ? h('span', { class: 'review-del' }, `−${removed}`) : null))
      }))
  }

  private diff(pr: PullRequestDetail): HTMLElement {
    const file = pr.files.find(file => file.path === this.selected)
    const region = h('section', { class: `review-diff${this.split ? ' review-split' : ''}`, 'aria-label': this.split ? 'Side-by-side diff' : 'Unified diff' },
      h('div', { class: 'review-diff-title' },
        h('h3', { dir: 'auto' }, file?.path ?? 'Pick a file to see its changes'),
        file ? this.layoutToggle() : null))
    if (!file) return region
    const threads = pr.threads.filter(thread => !thread.outdated && thread.anchor?.path === file.path)
    const rendered = new Set<string>()
    const hunks = parseUnifiedDiff(file.patch)
    if (!hunks.length) region.append(h('p', { class: 'review-placeholder' },
      file.tooLarge ? 'This file is too big to show here. Open it in the browser to see it.' : "There's no text diff for this file, so it is probably binary or only renamed."))
    /** Threads, drafts and the comment box that belong under a row, for the line numbers it shows on each side. */
    const extras = (oldNo: number | null, newNo: number | null, anchors: (LineAnchor | null)[]): HTMLElement[] => {
      const out: HTMLElement[] = []
      for (const thread of threads) {
        if (!thread.anchor || rendered.has(thread.id)) continue
        if (thread.anchor.line !== (thread.anchor.side === 'LEFT' ? oldNo : newNo)) continue
        out.push(this.thread(thread))
        rendered.add(thread.id)
      }
      for (const anchor of anchors) {
        if (!anchor) continue
        const target: DraftTarget = { kind: 'line', anchor }
        const key = targetKey(target)
        const saved = this.drafts().get(key)
        const draft = saved?.headSha === pr.headSha ? saved : undefined
        if (draft || this.composer && targetKey(this.composer.target) === key) {
          out.push(h('div', { class: 'review-thread' }, draft ? this.savedDraft(draft) : null, this.form(target, `Comment on line ${anchor.line}`)))
        }
      }
      return out
    }
    for (const hunk of hunks) {
      region.append(h('div', { class: 'review-hunk' }, h('code', {}, `Lines ${hunk.newStart}–${hunk.newStart + Math.max(0, hunk.newCount - 1)}`)))
      if (this.split) {
        for (const row of splitRows(hunk)) {
          const left = row.left && row.left.kind === 'del' ? { path: file.path, side: 'LEFT' as const, line: row.left.no } : null
          const right = row.right && row.right.kind === 'add' ? { path: file.path, side: 'RIGHT' as const, line: row.right.no } : null
          region.append(h('div', { class: 'review-srow' }, this.splitSide(row.left, left), this.splitSide(row.right, right)),
            ...extras(row.left?.no ?? null, row.right?.no ?? null, [left, right]))
        }
        continue
      }
      for (const line of hunk.lines) {
        const anchor = this.lineAnchor(file.path, line)
        region.append(this.diffLine(line, anchor), ...extras(line.oldNo, line.newNo, [anchor]))
      }
    }
    for (const thread of threads) if (!rendered.has(thread.id)) region.append(this.thread(thread))
    return region
  }

  private layoutToggle(): HTMLElement {
    const option = (split: boolean, label: string): HTMLElement => h('button', {
      type: 'button', class: `review-layout${this.split === split ? ' on' : ''}`, 'aria-pressed': String(this.split === split),
      onClick: () => { this.split = split; localStorage.setItem(SPLIT_KEY, split ? '1' : '0'); this.render() }
    }, label)
    return h('div', { class: 'review-layouts', role: 'group', 'aria-label': 'Diff layout' }, option(false, 'Unified'), option(true, 'Side by side'))
  }

  private splitSide(side: SplitRow['left'], anchor: LineAnchor | null): HTMLElement {
    if (!side) return h('div', { class: 'review-sside empty' })
    const code = h('code', {})
    let at = 0
    for (const [from, to] of side.marks) {
      if (from > at) code.append(side.text.slice(at, from))
      code.append(h('mark', {}, side.text.slice(from, to)))
      at = to
    }
    code.append(side.text.slice(at))
    return h('div', { class: `review-sside ${side.kind}` },
      anchor ? h('button', { type: 'button', class: 'review-line-add', disabled: this.busy,
        'aria-label': `Add comment on ${anchor.side === 'LEFT' ? 'removed ' : ''}line ${anchor.line}`,
        onClick: () => this.compose({ kind: 'line', anchor }) }, '+') : h('span', {}),
      h('span', { class: 'review-line-no' }, String(side.no)), code)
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
    const collapsed = this.collapsed.has(thread.id)
    const first = thread.comments[0]
    const replies = thread.comments.length - 1
    const target: DraftTarget = { kind: 'reply', thread }
    const draft = this.drafts().get(targetKey(target))
    const canAct = actionableThread(isAzurePr(this.pr?.url ?? '') ? 'azure' : 'github', thread.id)
    const where = thread.outdated ? `on an older version of ${position(thread.anchor)}` : thread.anchor ? `on line ${thread.anchor.line}` : ''
    return h('article', { class: `review-thread${thread.resolved ? ' resolved' : ''}`, 'data-review-thread': thread.id },
      h('button', { class: 'review-thread-toggle', type: 'button', 'aria-expanded': String(!collapsed), 'aria-label': `Thread by ${first?.author || 'someone'} ${where}${thread.resolved ? ', resolved' : ''}`.trim(), onClick: () => {
        if (collapsed) this.collapsed.delete(thread.id)
        else this.collapsed.add(thread.id)
        this.threadId = thread.id
        this.render()
        this.focusThread()
      } },
      collapsed ? h('strong', { dir: 'auto' }, first?.author || 'Discussion') : null,
      h('span', { class: 'review-dim' }, [collapsed ? where : where.replace(/^on /, 'On '), collapsed && replies > 0 ? plural(replies, 'reply', 'replies') : '', thread.resolved ? 'resolved' : ''].filter(Boolean).join(' · ') || 'Discussion'),
      collapsed && first ? h('span', { class: 'review-thread-preview', dir: 'auto' }, first.text) : null),
      !collapsed ? h('div', { class: 'review-discussion' },
        ...thread.comments.map(comment => commentRow(comment)),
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

  /** Comments on the whole pull request, outdated threads and failed pipelines, above the diff. Hidden when there are none. */
  private conversation(pr: PullRequestDetail): HTMLElement | null {
    const general = pr.threads.filter(thread => thread.outdated || !thread.anchor || !pr.files.some(file => file.path === thread.anchor?.path))
    const unplaced = this.unplacedDrafts(pr)
    const draft = this.drafts().get('overall')
    const form = this.form(overall, 'Comment on the whole pull request')
    const failed = pr.pipelines.filter(pipeline => pipeline.status === 'failed')
    if (!general.length && !unplaced.length && !draft && !form && !failed.length) return null
    return h('section', { class: 'review-conversation', 'aria-label': 'Conversation' },
      h('h3', {}, 'Conversation'),
      ...failed.map(pipeline => h('div', { class: 'review-pipeline' },
        h('span', { class: 'delivery-failed', dir: 'auto' }, `${pipeline.name} failed`),
        pipeline.rerunnable ? this.button('Run it again', () => void this.rerun(pipeline)) : null)),
      ...general.map(thread => this.thread(thread)),
      unplaced.length ? h('section', { class: 'review-unplaced', 'aria-label': 'Unplaced line drafts', tabindex: '-1' },
        h('p', { class: 'review-dim' }, 'These drafts were on lines that changed since you wrote them. Discard them before you submit.'),
        ...unplaced.map(draft => this.savedDraft(draft, true))) : null,
      draft ? this.savedDraft(draft) : null,
      form)
  }

  /** Appears once there is something to send. */
  private draftBar(): HTMLElement | null {
    const count = this.drafts().size
    if (!count) return null
    const submit = this.button('Submit review', () => void this.submit('comment'), false)
    return h('div', { class: 'review-draftbar review-submit' },
      h('span', { role: 'status' }, `${plural(count, 'comment')} ready to send`),
      h('div', { class: 'delivery-actions' }, submit,
        this.button('Approve', () => void this.submit('approve'), true, 'Approve and send your comments (A)')))
  }

  private savedDraft(draft: Draft, unplaced = false): HTMLElement {
    const label = unplaced && draft.target.kind === 'line' ? `Your draft on ${position(draft.target.anchor)}` : 'Your draft, sent when you submit'
    return h('div', { class: 'review-draft' }, h('span', { class: 'review-dim' }, label), h('p', { dir: 'auto' }, draft.text),
      h('div', { class: 'delivery-actions' }, unplaced ? null : this.button('Edit', () => this.compose(draft.target)),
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
    const input = h('textarea', { class: 'text-input', rows: '3', maxlength: '32000', 'aria-label': label, placeholder: 'Write a comment…', dir: 'auto', disabled: this.busy })
    input.value = composer.text
    input.addEventListener('input', () => { composer.text = input.value; input.setCustomValidity('') })
    return h('div', { class: 'review-form' }, input,
      h('div', { class: 'delivery-actions' },
        this.button(target.kind === 'reply' ? 'Add reply to review' : 'Add to review', () => {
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
      this.error = 'Discard the drafts on changed lines, in Conversation, before submitting.'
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

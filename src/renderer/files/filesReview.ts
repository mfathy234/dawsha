import { statusLetter } from '../../shared/gitStatus'
import { normalizeFolder } from '../../shared/folderKey'
import { blameLines, type BlameSource } from '../../shared/fileActivity'
import { draftCommitMessage, stepReview } from '../../shared/review'
import { groupCheckouts, type CheckoutInput } from '../../shared/allSessions'
import { anchorDraft, openDrafts, snippetAt, type ReviewDraft } from '../../shared/reviewDrafts'
import { api } from '../api'
import { derivePanes } from '../derive'
import { addDraft, changeDraft, draftsOf, isEditing, reanchor, removeDrafts, sendDrafts, startEditing, stopEditing } from '../reviewDrafts'
import { folderOfPane, store } from '../state'
import { FileDoc } from './fileDoc'
import { neighbourFile } from './changeStep'
import { openReviewFileInFiles } from './filesActions'
import { orderSessions } from './sessionTouch'
import { LatestGate } from './asyncGuard'
import { commitDialog } from './commitDialog'
import { NO_ANNOTATIONS, type DraftComment } from './editorApi'
import type { ReviewFile } from './reviewPanel'
import type { CommentRow } from './reviewComments'
import { openContextMenu } from '../components/contextMenu'
import { confirmDialog } from '../components/dialogs'
import { toast } from '../components/toast'
import type { FilesContext } from './filesContext'
import type { FilesModel } from './filesModel'
import { baseName } from './filesUtil'
import type { DocSet } from './filesModel'

export class FilesReview {
  private readonly annotationSignature = new WeakMap<FileDoc, string>()
  private readonly groupGate = new LatestGate()

  constructor(private readonly ctx: FilesContext) {}

  private get m(): FilesModel {
    return this.ctx.m
  }

  reviewFiles(): ReviewFile[] {
    return this.m.statusFiles.map((file) => ({ path: file.path, letter: statusLetter(file), added: file.added, removed: file.removed }))
  }

  visibleDrafts(set: DocSet): ReviewDraft[] {
    return draftsOf(set.folder).filter((draft) => draft.status !== 'dismissed')
  }

  commentRows(set: DocSet): CommentRow[] {
    return this.visibleDrafts(set).map((draft) => {
      const doc = set.docs.get(draft.path)
      const outdated = doc?.status === 'ready' && doc.changes ? anchorDraft(draft, doc.text().split('\n')).outdated : false
      return { id: draft.id, path: draft.path, line: draft.line, ...(draft.endLine ? { endLine: draft.endLine } : {}), text: draft.text, sent: draft.status === 'sent', outdated }
    })
  }

  sendLabel(): string {
    const sessions = this.ctx.menus.liveSessions()
    return sessions.length === 1 ? sessions[0].agent : 'agent'
  }

  renderReview(updateCounts = true): void {
    const set = this.m.set
    if (!set) return
    const files = this.reviewFiles()
    const paths = new Set(files.map((file) => file.path))
    for (const path of [...set.review.viewed]) if (!paths.has(path)) set.review.viewed.delete(path)
    const counts = new Map<string, number>()
    for (const comment of openDrafts(draftsOf(set.folder), set.folder)) if (comment.text.trim() !== '') counts.set(comment.path, (counts.get(comment.path) ?? 0) + 1)
    const total = [...counts.values()].reduce((sum, count) => sum + count, 0)
    this.ctx.explorer.review.render({
      newFolders: this.m.newFolders, files, current: set.review.current ?? set.active, viewed: set.review.viewed, commentCounts: counts, commentTotal: total, note: set.review.note,
      scope: set.review.scope, groups: set.review.groups, comments: this.commentRows(set), sendLabel: this.sendLabel()
    })
    if (updateCounts) this.syncAnnotations()
  }

  setReviewScope(scope: 'checkout' | 'all'): void {
    const set = this.m.set
    if (!set || set.review.scope === scope) return
    set.review.scope = scope
    if (scope === 'all') set.review.groups = null
    this.renderReview(false)
    if (scope === 'all') void this.loadGroups()
  }

  async loadGroups(): Promise<void> {
    const target = this.m.target
    const set = this.m.set
    if (!target || !set) return
    const ticket = this.groupGate.begin()
    await this.ctx.shell.refreshCheckouts()
    if (!ticket.current() || this.m.set !== set) return
    const state = store.state
    const views = derivePanes(state).filter((view) => view.pane.projectId === target.projectId && view.agent !== 'shell')
    const places = this.m.checkouts.filter((checkout) => !checkout.unavailable)
    const known = places.length > 0 ? places : [{ folder: target.folder, branch: '', main: true }]
    const inputs: CheckoutInput[] = await Promise.all(known.map(async (checkout) => {
      const result = await api.gitStatus(checkout.folder).catch(() => null)
      const files = result?.ok ? result.status.files.map((file) => ({ path: file.path, letter: statusLetter(file), added: file.added, removed: file.removed })) : []
      const sessions = views
        .filter((view) => normalizeFolder(folderOfPane(state, view.pane) ?? '') === normalizeFolder(checkout.folder))
        .map((view) => ({ paneId: view.pane.id, title: view.title, agent: view.agent as 'claude' | 'codex' }))
      return { folder: checkout.folder, main: checkout.main, branch: checkout.branch || null, files, sessions }
    }))
    if (!ticket.current() || this.m.set !== set) return
    set.review.groups = groupCheckouts(inputs)
    this.renderReview(false)
  }

  async openAcross(folder: string, path: string): Promise<void> {
    const target = this.m.target
    if (!target) return
    if (normalizeFolder(folder) === normalizeFolder(target.folder)) {
      this.setReviewScope('checkout')
      await this.reviewOpen(path)
      return
    }
    openReviewFileInFiles({ projectId: target.projectId, folder }, path)
  }

  async jumpToComment(id: string, edit = false): Promise<void> {
    const set = this.m.set
    const draft = set ? draftsOf(set.folder).find((candidate) => candidate.id === id) : undefined
    if (!set || !draft) return
    await this.reviewOpen(draft.path)
    const doc = this.m.active()
    if (edit && draft.status === 'open') startEditing(id)
    if (doc && doc.path === draft.path && doc.editor) doc.editor.reveal(doc.editor.posAt(draft.line, 1))
  }

  async reviewOpen(path: string): Promise<void> {
    const set = this.m.set
    if (!set) return
    set.review.current = path
    await this.ctx.tabs.openFile(path, { pin: true })
    const doc = this.m.active()
    if (doc && doc.path === path && doc.status === 'ready' && !doc.changes && !doc.deleted) await doc.toggleChanges()
    this.renderReview()
  }

  async followTo(path: string): Promise<void> {
    await this.ctx.tabs.openFile(path, { pin: false })
    const doc = this.m.active()
    if (!doc || doc.path !== path || doc.status !== 'ready' || doc.deleted || doc.noRepo) return
    if (!doc.changes) await doc.toggleChanges()
    doc.editor?.stepChange(1, true)
    this.renderReview()
  }

  /** F7 and Shift+F7: the next or previous change; past the last one in a review pass, the next file's first. */

  async stepChange(direction: 1 | -1): Promise<void> {
    const doc = this.m.active()
    const set = this.m.set
    if (!doc || !set || doc.status !== 'ready' || doc.deleted || doc.noRepo) return
    if (!doc.changes) {
      await doc.toggleChanges()
      doc.editor?.stepChange(direction, true)
      return
    }
    if (doc.editor?.stepChange(direction)) return
    const next = this.ctx.explorer.currentMode() === 'review' ? neighbourFile(this.reviewFiles().map((file) => file.path), set.review.current ?? set.active, direction) : null
    if (!next) return this.ctx.status.setFlash(direction === 1 ? 'That was the last change.' : 'That was the first change.')
    await this.reviewOpen(next)
    this.m.active()?.editor?.stepChange(direction, true)
  }

  async reviewStep(direction: 1 | -1): Promise<void> {
    const set = this.m.set
    if (!set) return
    const files = this.reviewFiles()
    const current = files.findIndex((file) => file.path === (set.review.current ?? set.active))
    const next = stepReview(files.length, current, direction)
    if (next >= 0) await this.reviewOpen(files[next].path)
  }

  toggleViewed(path: string, viewed: boolean): void {
    const set = this.m.set
    if (!set) return
    if (viewed) set.review.viewed.add(path)
    else set.review.viewed.delete(path)
    this.renderReview(false)
  }

  sendReview(anchor: HTMLElement): void {
    const set = this.m.set
    if (!set) return
    const open = openDrafts(draftsOf(set.folder), set.folder)
    const note = set.review.note.trim()
    if (open.length === 0 && note === '') return
    const sessions = this.ctx.menus.liveSessions()
    const send = (target: { paneId: string; title: string; agent: string }): void => {
      if (sendDrafts(target, open, { prefix: set.prefix, note })) set.review.note = ''
      this.renderReview(false)
    }
    if (sessions.length === 0) {
      toast('Open a session to send review comments to.', 'info')
      return
    }
    const owners = new Set(open.map((draft) => draft.paneId).filter((id): id is string => id !== undefined))
    const owner = owners.size === 1 ? sessions.find((session) => owners.has(session.paneId)) : undefined
    if (sessions.length === 1 || owner) {
      send(owner ?? sessions[0])
      return
    }
    const box = anchor.getBoundingClientRect()
    openContextMenu({
      x: box.left, y: box.top, label: 'Send comments to', returnFocus: anchor,
      entries: [{ heading: 'Send to session' }, ...sessions.map((session) => ({ label: session.title, run: () => send(session) }))]
    })
  }

  sessionForDraft(paths: readonly string[]): string | null {
    let best: { title: string; edits: number } | null = null
    const totals = new Map<string, { title: string; edits: number }>()
    for (const path of paths) {
      for (const session of this.m.touches.get(path) ?? []) {
        const known = totals.get(session.paneId) ?? { title: session.title, edits: 0 }
        totals.set(session.paneId, { ...known, edits: known.edits + session.edits })
      }
    }
    for (const entry of totals.values()) if (!best || entry.edits > best.edits) best = entry
    return best?.title ?? orderSessions([...this.m.touches.values()].flat())[0]?.title ?? null
  }

  async commitChanges(): Promise<void> {
    const set = this.m.set
    if (!set) return
    const files = this.reviewFiles()
    if (files.length === 0) return
    const hash = await commitDialog({
      folder: set.folder,
      files,
      draft: draftCommitMessage({ sessionTitle: this.sessionForDraft(files.map((file) => file.path)), paths: files.map((file) => file.path) })
    })
    if (!hash) return
    toast(`Committed ${hash}`, 'info')
    this.ctx.inspector.clearCommits()
    await this.ctx.tree.loadTree()
    this.ctx.tabs.checkOpenDocs()
    for (const doc of set.docs.values()) void doc.refreshStat()
  }

  async discardFile(path: string): Promise<void> {
    const set = this.m.set
    if (!set) return
    const name = baseName(path)
    const entry = this.m.statusFiles.find((file) => file.path === path)
    const confirmed = await confirmDialog({
      title: `Discard changes to ${name}?`,
      body: `${path}\n${entry?.untracked ? 'This file is new, so discarding deletes it.' : 'The file goes back to its last commit.'}\nThis cannot be undone.`,
      confirmLabel: `Discard ${name}`
    })
    if (!confirmed) return
    const result = await api.gitDiscard({ folder: set.folder, paths: [path] }).catch((error: Error) => ({ ok: false as const, error: error.message }))
    if (!result.ok) {
      toast(result.error)
      return
    }
    removeDrafts((draft) => draft.folder === set.folder && draft.path === path && draft.status === 'open')
    toast(`Discarded changes to ${name}`, 'info')
    await this.ctx.tree.loadTree()
    this.ctx.tabs.checkOpenDocs([path])
  }

  addComment(doc: FileDoc, line: number, endLine?: number): void {
    const set = this.m.set
    if (!set) return
    const lines = doc.text().split('\n')
    const sessions = this.ctx.menus.liveSessions()
    addDraft({
      folder: set.folder, ...(sessions.length === 1 ? { paneId: sessions[0].paneId } : {}), path: doc.path, line, ...(endLine ? { endLine } : {}),
      lineText: lines[line - 1] ?? '', snippet: snippetAt(lines, line, new Set(doc.addedLines())), text: ''
    })
  }

  async deleteComment(id: string): Promise<void> {
    const comment = draftsOf(this.m.set?.folder ?? '').find((candidate) => candidate.id === id)
    if (!comment) return
    const confirmed = await confirmDialog({
      title: 'Delete this comment?',
      body: `${comment.path}:${comment.line}\n${comment.text}`,
      confirmLabel: `Delete comment on line ${comment.line}`
    })
    if (confirmed) changeDraft(id, () => null)
  }

  blameFor(doc: FileDoc): ReadonlyMap<number, ReturnType<typeof blameLines> extends Map<number, infer V> ? V : never> {
    const sources: BlameSource[] = (this.m.touches.get(doc.path) ?? []).map((session) => ({ key: session.paneId, label: session.title, agent: session.agent, edits: session.records }))
    return blameLines(doc.addedLines(), sources, doc.text())
  }

  syncAnnotations(): void {
    const doc = this.m.active()
    const set = this.m.set
    if (!doc || !set || doc.status !== 'ready') return
    const lines = doc.changes ? doc.text().split('\n') : []
    const added = new Set(doc.addedLines())
    const moves = new Map<string, { line: number; endLine?: number; snippet: string[] }>()
    const comments: DraftComment[] = []
    for (const draft of this.visibleDrafts(set).filter((candidate) => candidate.path === doc.path)) {
      if (!doc.changes) break
      const anchor = anchorDraft(draft, lines)
      if (anchor.line === null) continue
      const shift = anchor.line - draft.line
      if (anchor.moved && !doc.dirty) moves.set(draft.id, { line: anchor.line, ...(draft.endLine ? { endLine: draft.endLine + shift } : {}), snippet: snippetAt(lines, anchor.line, added) })
      comments.push({ ...draft, line: anchor.line, ...(draft.endLine ? { endLine: draft.endLine + shift } : {}), editing: isEditing(draft.id) })
    }
    if (moves.size > 0) queueMicrotask(() => reanchor(moves))
    if (doc.changes) this.ctx.tools.changes.load(doc)
    const blame = doc.changes ? this.blameFor(doc) : new Map()
    const signature = `${doc.changes}|${JSON.stringify(comments)}|${JSON.stringify([...blame.entries()])}|${this.ctx.tools.changes.signature(doc)}`
    if (this.annotationSignature.get(doc) === signature) return
    this.annotationSignature.set(doc, signature)
    if (!doc.changes) {
      doc.annotate(NO_ANNOTATIONS)
      return
    }
    doc.annotate({
      ...this.ctx.tools.changes.annotations(doc, blame),
      review: {
        comments, blame,
        onAdd: (line, endLine) => this.addComment(doc, line, endLine),
        onEdit: (id) => startEditing(id),
        onSave: (id, text) => changeDraft(id, (comment) => (text.trim() === '' ? null : { ...comment, text: text.trim() })),
        onCancel: (id) => {
          const comment = draftsOf(set.folder).find((candidate) => candidate.id === id)
          if (!comment || comment.text.trim() === '') changeDraft(id, () => null)
          else stopEditing(id)
        },
        onDelete: (id) => void this.deleteComment(id)
      }
    })
  }
}

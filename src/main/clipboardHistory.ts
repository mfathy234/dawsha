import { randomUUID } from 'node:crypto'
import {
  addClip,
  clearUnpinned,
  clipKind,
  clipPreview,
  removeClip,
  searchClips,
  togglePin,
  type ClipEntry
} from '../shared/clipboardHistory'
import type { ClipPage, ClipQuery } from '../shared/appTools'
import type { DataFile } from './dataFile'

const FIRST_WRITE_MS = 2000
const MAX_PAGE = 100

export interface ClipboardHistoryDeps {
  file: Pick<DataFile<ClipEntry[]>, 'load' | 'save'>
  enabled: () => boolean
  persisted: () => boolean
  writeText: (text: string) => void
  changed: () => void
  now?: () => number
  newId?: () => string
}

/** The list of what was copied inside Dawsha. It is read from disk (and decrypted) only when the panel is first opened or the first write is due. */
export class ClipboardHistory {
  private list: readonly ClipEntry[] = []
  private loading: Promise<void> | null = null
  private loaded = false
  private queued: string[] = []
  private timer: ReturnType<typeof setTimeout> | undefined

  constructor(private readonly deps: ClipboardHistoryDeps) {}

  private ensureLoaded(): Promise<void> {
    if (this.loaded) return Promise.resolve()
    this.loading ??= this.deps.file.load().then((stored) => {
      const now = (this.deps.now ?? Date.now)()
      this.list = stored ?? []
      this.loaded = true
      const waiting = this.queued
      this.queued = []
      for (const text of waiting) this.list = addClip(this.list, text, now, (this.deps.newId ?? randomUUID)())
      if (waiting.length > 0) this.persist()
    })
    return this.loading
  }

  private persist(): void {
    this.deps.file.save([...this.list])
    this.deps.changed()
  }

  record(text: string): void {
    if (!this.deps.enabled() || typeof text !== 'string') return
    if (!this.loaded) {
      this.queued.push(text)
      if (this.queued.length > 50) this.queued.shift()
      this.timer ??= setTimeout(() => { this.timer = undefined; void this.ensureLoaded() }, FIRST_WRITE_MS)
      this.timer.unref?.()
      return
    }
    const next = addClip(this.list, text, (this.deps.now ?? Date.now)(), (this.deps.newId ?? randomUUID)())
    if (next === this.list) return
    this.list = next
    this.persist()
  }

  async page(request: ClipQuery): Promise<ClipPage> {
    await this.ensureLoaded()
    const matching = searchClips(this.list, String(request.query ?? ''), request.pinnedOnly === true)
    const offset = Math.max(0, Math.floor(Number(request.offset) || 0))
    const limit = Math.min(MAX_PAGE, Math.max(1, Math.floor(Number(request.limit) || MAX_PAGE)))
    return {
      items: matching.slice(offset, offset + limit).map((clip) => ({
        id: clip.id, preview: clipPreview(clip.text), truncated: clip.text.length > clipPreview(clip.text).length, length: clip.text.length, kind: clipKind(clip.text), at: clip.at, pinned: clip.pinned
      })),
      total: matching.length,
      pinned: this.list.filter((clip) => clip.pinned).length,
      all: this.list.length,
      persisted: this.deps.persisted()
    }
  }

  async text(id: string): Promise<string | null> {
    await this.ensureLoaded()
    return this.list.find((clip) => clip.id === id)?.text ?? null
  }

  async copy(id: string): Promise<boolean> {
    const text = await this.text(id)
    if (text === null) return false
    this.deps.writeText(text)
    this.list = addClip(this.list, text, (this.deps.now ?? Date.now)(), id)
    this.persist()
    return true
  }

  async togglePin(id: string): Promise<void> {
    await this.ensureLoaded()
    this.list = togglePin(this.list, id)
    this.persist()
  }

  async remove(id: string): Promise<void> {
    await this.ensureLoaded()
    this.list = removeClip(this.list, id)
    this.persist()
  }

  async clearUnpinned(): Promise<number> {
    await this.ensureLoaded()
    const before = this.list.length
    this.list = clearUnpinned(this.list)
    this.persist()
    return before - this.list.length
  }
}

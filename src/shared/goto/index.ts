import { letterMask, loadQuery, mergeRanges, scoreLoaded, traceback } from './match'
import type { GotoKind } from './query'

export interface GotoItem {
  id: string
  kind: GotoKind
  name: string
  /** The folder of a file, the namespace or owner of a symbol, the category of a command. Shown dimmed. */
  detail: string
  data?: unknown
}

export interface GotoHit {
  item: GotoItem
  score: number
  nameRanges: Array<[number, number]>
  detailRanges: Array<[number, number]>
}

const KINDS: GotoKind[] = ['type', 'file', 'symbol', 'command']
const PATH_DISCOUNT = 2

export function fileItems(paths: readonly string[]): GotoItem[] {
  return paths.map((path) => {
    const slash = path.lastIndexOf('/')
    return { id: `file:${path}`, kind: 'file', name: path.slice(slash + 1), detail: slash < 0 ? '' : path.slice(0, slash), data: path }
  })
}

/** Items of one kind in parallel arrays, so a search is a flat loop: masks reject most items before any scoring happens. */
class Bucket {
  private items: GotoItem[] = []
  private lowers: string[] = []
  private fulls: string[] = []
  private fullLowers: string[] = []
  private masks = new Int32Array(1024)
  private fullMasks = new Int32Array(1024)
  private readonly slots = new Map<string, number>()

  constructor(private readonly byPath: boolean) {}

  get size(): number { return this.items.length }

  private grow(): void {
    if (this.items.length < this.masks.length) return
    const masks = new Int32Array(this.masks.length * 2)
    masks.set(this.masks)
    this.masks = masks
    const fullMasks = new Int32Array(this.fullMasks.length * 2)
    fullMasks.set(this.fullMasks)
    this.fullMasks = fullMasks
  }

  private put(slot: number, item: GotoItem): void {
    const full = this.byPath && item.detail ? `${item.detail}/${item.name}` : item.name
    this.items[slot] = item
    this.lowers[slot] = item.name.toLowerCase()
    this.fulls[slot] = full
    this.fullLowers[slot] = full.toLowerCase()
    this.masks[slot] = letterMask(item.name)
    this.fullMasks[slot] = letterMask(full) | this.masks[slot]
  }

  add(items: readonly GotoItem[]): void {
    for (const item of items) {
      const existing = this.slots.get(item.id)
      if (existing !== undefined) { this.put(existing, item); continue }
      this.grow()
      const slot = this.items.length
      this.slots.set(item.id, slot)
      this.put(slot, item)
    }
  }

  remove(ids: Iterable<string>): void {
    for (const id of ids) {
      const slot = this.slots.get(id)
      if (slot === undefined) continue
      const last = this.items.length - 1
      this.slots.delete(id)
      if (slot !== last) {
        this.items[slot] = this.items[last]
        this.lowers[slot] = this.lowers[last]
        this.fulls[slot] = this.fulls[last]
        this.fullLowers[slot] = this.fullLowers[last]
        this.masks[slot] = this.masks[last]
        this.fullMasks[slot] = this.fullMasks[last]
        this.slots.set(this.items[slot].id, slot)
      }
      this.items.length = last
      this.lowers.length = last
      this.fulls.length = last
      this.fullLowers.length = last
    }
  }

  clear(): void {
    this.items = []
    this.lowers = []
    this.fulls = []
    this.fullLowers = []
    this.slots.clear()
  }

  ids(): string[] { return [...this.slots.keys()] }

  first(limit: number): GotoItem[] { return this.items.slice(0, limit) }

  search(query: string, limit: number): GotoHit[] {
    const m = loadQuery(query)
    if (m <= 0 || limit <= 0) return []
    const wanted = letterMask(query.replace(/ /g, ''))
    const heapScore = new Int32Array(limit)
    const heapSlot = new Int32Array(limit)
    let count = 0
    const { items, lowers, masks, fulls, fullLowers, fullMasks, byPath } = this
    for (let slot = 0; slot < items.length; slot++) {
      let score: number | null = null
      if ((masks[slot] & wanted) === wanted) score = scoreLoaded(m, items[slot].name, lowers[slot])
      if (score === null && byPath && m > 1 && (fullMasks[slot] & wanted) === wanted) {
        const viaPath = scoreLoaded(m, fulls[slot], fullLowers[slot])
        if (viaPath !== null) score = Math.floor(viaPath / PATH_DISCOUNT) - 500
      }
      if (score === null) continue
      if (count < limit) {
        let child = count++
        while (child > 0) {
          const parent = (child - 1) >> 1
          if (heapScore[parent] <= score) break
          heapScore[child] = heapScore[parent]
          heapSlot[child] = heapSlot[parent]
          child = parent
        }
        heapScore[child] = score
        heapSlot[child] = slot
      } else if (score > heapScore[0]) {
        let parent = 0
        for (;;) {
          let child = parent * 2 + 1
          if (child >= count) break
          if (child + 1 < count && heapScore[child + 1] < heapScore[child]) child++
          if (heapScore[child] >= score) break
          heapScore[parent] = heapScore[child]
          heapSlot[parent] = heapSlot[child]
          parent = child
        }
        heapScore[parent] = score
        heapSlot[parent] = slot
      }
    }
    const hits: GotoHit[] = []
    for (let i = 0; i < count; i++) hits.push(this.hit(query, heapSlot[i], heapScore[i]))
    return hits.sort((a, b) => b.score - a.score || a.item.name.length - b.item.name.length || a.item.name.localeCompare(b.item.name))
  }

  private hit(query: string, slot: number, score: number): GotoHit {
    const item = this.items[slot]
    const m = loadQuery(query)
    const byName = scoreLoaded(m, item.name, this.lowers[slot])
    if (byName !== null) return { item, score, nameRanges: mergeRanges(traceback(m, item.name)), detailRanges: [] }
    const full = this.fulls[slot]
    scoreLoaded(m, full, this.fullLowers[slot])
    const indexes = traceback(m, full)
    const offset = item.detail ? item.detail.length + 1 : 0
    return {
      item, score,
      detailRanges: mergeRanges(indexes.filter((index) => index < item.detail.length)),
      nameRanges: mergeRanges(indexes.filter((index) => index >= offset).map((index) => index - offset))
    }
  }
}

/** Everything Go to Everything can open, one bucket per kind. Built when first needed and patched afterwards. */
export class GotoIndex {
  private readonly buckets: Record<GotoKind, Bucket> = { type: new Bucket(false), file: new Bucket(true), symbol: new Bucket(false), command: new Bucket(false) }

  add(items: readonly GotoItem[]): void {
    for (const kind of KINDS) {
      const own = items.filter((item) => item.kind === kind)
      if (own.length) this.buckets[kind].add(own)
    }
  }

  remove(ids: readonly string[]): void {
    for (const kind of KINDS) this.buckets[kind].remove(ids)
  }

  set(kind: GotoKind, items: readonly GotoItem[]): void {
    this.buckets[kind].clear()
    this.buckets[kind].add(items)
  }

  /** Makes a kind equal to `items` by adding what is new and dropping what is gone; the rest is untouched. */
  sync(kind: GotoKind, items: readonly GotoItem[]): { added: number; removed: number } {
    const bucket = this.buckets[kind]
    const wanted = new Set(items.map((item) => item.id))
    const known = new Set(bucket.ids())
    const gone = [...known].filter((id) => !wanted.has(id))
    const fresh = items.filter((item) => !known.has(item.id))
    bucket.remove(gone)
    bucket.add(fresh)
    return { added: fresh.length, removed: gone.length }
  }

  size(kind: GotoKind): number { return this.buckets[kind].size }

  first(kind: GotoKind, limit: number): GotoItem[] { return this.buckets[kind].first(limit) }

  search(kind: GotoKind, query: string, limit: number): GotoHit[] {
    return this.buckets[kind].search(query, limit)
  }
}

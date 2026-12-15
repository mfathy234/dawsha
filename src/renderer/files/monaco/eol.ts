/** One content change in the line-feed buffer: `length` characters at `offset` became `text`. */
export interface TextChange {
  offset: number
  length: number
  text: string
}

interface Ending {
  pos: number
  text: string
}

const BREAK = /\r\n|\r|\n/g

/** The buffer holds `\n` only; this remembers what each break was on disk. A file with one style keeps no per-break list, so an edit costs nothing. */
export class LineEndings {
  private uniform: string | null = '\n'
  private breaks: Ending[] = []
  private fallback = '\n'

  constructor(text: string) {
    this.reset(text)
  }

  /** The buffer's text for a disk text: every break a plain line feed. */
  static normalise(text: string): string {
    return text.includes('\r') ? text.replace(/\r\n?/g, '\n') : text
  }

  reset(text: string): void {
    const found: Ending[] = []
    let extra = 0
    let single: string | null | undefined
    for (const match of text.matchAll(BREAK)) {
      found.push({ pos: match.index - extra, text: match[0] })
      extra += match[0].length - 1
      if (single === undefined) single = match[0]
      else if (single !== match[0]) single = null
    }
    this.fallback = found[0]?.text ?? '\n'
    this.uniform = single === null ? null : (single ?? '\n')
    this.breaks = this.uniform === null ? found : []
  }

  /** Applies the changes of one edit. They arrive last position first, so each offset is still valid when it is used. */
  apply(changes: readonly TextChange[]): void {
    if (this.uniform !== null) return
    for (const change of changes) this.applyOne(change)
  }

  private applyOne({ offset, length, text }: TextChange): void {
    const first = this.lowerBound(offset)
    const end = this.lowerBound(offset + length)
    const added: Ending[] = []
    for (let index = text.indexOf('\n'); index >= 0; index = text.indexOf('\n', index + 1)) added.push({ pos: offset + index, text: this.fallback })
    const delta = text.length - length
    const tail = this.breaks.slice(end)
    if (delta !== 0) for (const ending of tail) ending.pos += delta
    this.breaks = [...this.breaks.slice(0, first), ...added, ...tail]
  }

  private lowerBound(pos: number): number {
    let low = 0
    let high = this.breaks.length
    while (low < high) {
      const mid = (low + high) >>> 1
      if (this.breaks[mid].pos < pos) low = mid + 1
      else high = mid
    }
    return low
  }

  /** True when the file mixes line-ending styles. */
  get mixed(): boolean {
    return this.uniform === null
  }

  /** The text to write: the buffer with each break as it was on disk. */
  toDisk(buffer: string): string {
    if (this.uniform !== null) return this.uniform === '\n' ? buffer : buffer.replace(/\n/g, this.uniform)
    let index = 0
    return buffer.replace(/\n/g, (_match, pos: number) => {
      const ending = this.breaks[index]
      if (ending?.pos === pos) {
        index += 1
        return ending.text
      }
      return this.fallback
    })
  }
}

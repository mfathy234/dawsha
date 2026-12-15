import { h } from '../../dom'
import { stripAnsi } from './model'

const MAX_LINES = 5000
const TRIM_TO = 4000
const NEAR_BOTTOM_PX = 40

/** Scrolling text that only ever grows at the end and is trimmed at the start, so a stream never rebuilds what is already shown. */
export class OutputView {
  readonly el = h('pre', { class: 'dbg-out', tabindex: '0' })
  private node = document.createTextNode('')
  private lines = 0

  constructor() {
    this.el.append(this.node)
  }

  clear(): void {
    this.node.data = ''
    this.lines = 0
  }

  append(raw: string): void {
    const text = stripAnsi(raw)
    if (!text) return
    const follow = this.el.scrollHeight - this.el.scrollTop - this.el.clientHeight < NEAR_BOTTOM_PX
    this.node.appendData(text)
    this.lines += text.split('\n').length - 1
    if (this.lines > MAX_LINES) this.trim()
    if (follow) this.el.scrollTop = this.el.scrollHeight
  }

  private trim(): void {
    let cut = 0
    for (let dropped = this.lines - TRIM_TO; dropped > 0; dropped--) {
      const next = this.node.data.indexOf('\n', cut)
      if (next < 0) break
      cut = next + 1
    }
    this.node.deleteData(0, cut)
    this.lines = TRIM_TO
  }

  get text(): string {
    return this.node.data
  }
}

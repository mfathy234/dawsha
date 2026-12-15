import type { FlameData } from './speedscope'

export interface FlameBox {
  node: number
  x: number
  w: number
  depth: number
}

/** The call tree of a trace with the lookups a flame graph needs. Pure, so layout and search are tested without a canvas. */
export class FlameModel {
  readonly children: number[][]
  readonly depth: number[]

  constructor(readonly data: FlameData) {
    const rows = data.rows
    this.children = rows.map(() => [])
    this.depth = new Array<number>(rows.length).fill(0)
    for (let i = 1; i < rows.length; i++) {
      this.children[rows[i][4]].push(i)
      this.depth[i] = this.depth[rows[i][4]] + 1
    }
    for (const list of this.children) list.sort((a, b) => data.names[rows[a][0]].localeCompare(data.names[rows[b][0]]))
  }

  name(node: number): string {
    return this.data.names[this.data.rows[node][0]]
  }

  total(node: number): number {
    return this.data.rows[node][2]
  }

  self(node: number): number {
    return this.data.rows[node][3]
  }

  kind(node: number): number {
    return this.data.rows[node][1]
  }

  parent(node: number): number {
    return this.data.rows[node][4]
  }

  /** The deepest level of the subtree under `root`, counted from it. */
  height(root: number): number {
    let deepest = 0
    const stack = [root]
    while (stack.length > 0) {
      const node = stack.pop() as number
      deepest = Math.max(deepest, this.depth[node] - this.depth[root])
      for (const child of this.children[node]) stack.push(child)
    }
    return deepest + 1
  }

  /** Boxes of the subtree under `root`, scaled to `width` pixels; boxes narrower than `minPx` are left out with everything under them. */
  layout(root: number, width: number, minPx = 1): FlameBox[] {
    const total = this.total(root)
    if (total <= 0 || width <= 0) return []
    const out: FlameBox[] = []
    const stack: FlameBox[] = [{ node: root, x: 0, w: width, depth: 0 }]
    while (stack.length > 0) {
      const box = stack.pop() as FlameBox
      out.push(box)
      let x = box.x
      for (const child of this.children[box.node]) {
        const w = (this.total(child) / total) * width
        if (w >= minPx) stack.push({ node: child, x, w, depth: box.depth + 1 })
        x += w
      }
    }
    return out
  }

  /** The nodes whose name contains the text, ignoring case. */
  search(text: string): Set<number> {
    const needle = text.trim().toLowerCase()
    const found = new Set<number>()
    if (!needle) return found
    for (let i = 0; i < this.data.rows.length; i++) if (this.name(i).toLowerCase().includes(needle)) found.add(i)
    return found
  }

  /** Next sibling to the left (-1) or right (1) of a node, or null. */
  sibling(node: number, direction: -1 | 1): number | null {
    if (node === 0) return null
    const list = this.children[this.parent(node)]
    return list[list.indexOf(node) + direction] ?? null
  }

  firstChild(node: number): number | null {
    let best: number | null = null
    for (const child of this.children[node]) if (best === null || this.total(child) > this.total(best)) best = child
    return best
  }
}

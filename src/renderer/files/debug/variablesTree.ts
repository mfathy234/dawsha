import type { VariableInfo } from '../../../shared/debug'
import { api } from '../../api'
import { h, icon } from '../../dom'
import { DEBUG_ICONS } from './icons'

const LONG_VALUE = 80

interface Node {
  info: VariableInfo
  expanded: boolean
  children: VariableInfo[] | null
  more: boolean
  loading: boolean
}

/** Variables of one scope or watch: children load on expand, a page of 100 at a time. */
export class VariablesTree {
  readonly el = h('div', { class: 'dbg-vars', role: 'tree' })
  private readonly nodes = new Map<string, Node>()
  private roots: VariableInfo[] = []
  private rootsMore = false
  private rootsLoading = false

  constructor(private readonly sessionId: string, private readonly loadRoot: (start: number) => Promise<{ items: VariableInfo[]; hasMore: boolean }>) {}

  async load(): Promise<void> {
    const page = await this.loadRoot(0).catch(() => ({ items: [] as VariableInfo[], hasMore: false }))
    this.roots = page.items
    this.rootsMore = page.hasMore
    this.render()
  }

  get items(): readonly VariableInfo[] {
    return this.roots
  }

  private async page(path: string, ref: number, start: number): Promise<{ items: VariableInfo[]; hasMore: boolean }> {
    return api.debug.variables(this.sessionId, ref, start).catch(() => ({ items: [], hasMore: false }))
  }

  private async toggle(path: string, info: VariableInfo): Promise<void> {
    const node = this.nodes.get(path) ?? { info, expanded: false, children: null, more: false, loading: false }
    this.nodes.set(path, node)
    node.expanded = !node.expanded
    if (node.expanded && node.children === null && !node.loading) {
      node.loading = true
      this.render()
      const page = await this.page(path, info.ref, 0)
      node.children = page.items
      node.more = page.hasMore
      node.loading = false
    }
    this.render()
  }

  private async more(path: string, info: VariableInfo): Promise<void> {
    const node = this.nodes.get(path)
    if (!node?.children || node.loading) return
    node.loading = true
    const page = await this.page(path, info.ref, node.children.length)
    node.children = [...node.children, ...page.items]
    node.more = page.hasMore
    node.loading = false
    this.render()
  }

  private async moreRoots(): Promise<void> {
    if (this.rootsLoading) return
    this.rootsLoading = true
    const page = await this.loadRoot(this.roots.length).catch(() => ({ items: [] as VariableInfo[], hasMore: false }))
    this.roots = [...this.roots, ...page.items]
    this.rootsMore = page.hasMore
    this.rootsLoading = false
    this.render()
  }

  private row(info: VariableInfo, path: string, depth: number, out: HTMLElement[]): void {
    const node = this.nodes.get(path)
    const expandable = info.ref > 0
    const value = info.truncated ? `${info.value}…` : info.value
    out.push(h('div', { class: 'dbg-var', role: 'treeitem', 'aria-expanded': expandable ? String(!!node?.expanded) : undefined, style: `--depth:${depth}`, 'data-name': info.name },
      expandable
        ? h('button', { class: 'dbg-twist', type: 'button', 'aria-label': `${node?.expanded ? 'Collapse' : 'Expand'} ${info.name}`, onClick: () => void this.toggle(path, info) }, icon(DEBUG_ICONS.chevron))
        : h('span', { class: 'dbg-twist none' }),
      h('span', { class: 'dbg-var-name' }, info.name),
      h('span', { class: value.length > LONG_VALUE || value.includes('\n') ? 'dbg-var-value long' : 'dbg-var-value', title: info.truncated ? `${info.type ?? ''} (cut at 4 KB)`.trim() : info.type ?? '' }, value),
      info.truncated ? h('span', { class: 'dbg-var-cut' }, 'cut') : null))
    if (!node?.expanded) return
    if (node.loading && !node.children) out.push(h('div', { class: 'dbg-var-note', style: `--depth:${depth + 1}` }, 'Loading...'))
    for (const child of node.children ?? []) this.row(child, `${path}/${child.name}`, depth + 1, out)
    if (node.more) out.push(h('button', { class: 'dbg-more', type: 'button', style: `--depth:${depth + 1}`, onClick: () => void this.more(path, info) }, 'Show more'))
  }

  private render(): void {
    const rows: HTMLElement[] = []
    for (const info of this.roots) this.row(info, info.name, 0, rows)
    if (this.rootsMore) rows.push(h('button', { class: 'dbg-more', type: 'button', onClick: () => void this.moreRoots() }, 'Show more'))
    if (!rows.length) rows.push(h('div', { class: 'dbg-var-note' }, 'Nothing to show'))
    this.el.replaceChildren(...rows)
  }
}

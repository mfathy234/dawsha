/** Turns a speedscope export (as dotnet-trace writes it) into one compact call tree plus a hot-spot list. Pure, so main and tests share it. */

export type FrameKind = 0 | 1 | 2 | 3
export const FRAME_KIND_LABEL: Record<FrameKind, string> = { 0: 'App code', 1: 'Framework', 2: 'Data and I/O', 3: 'Runtime' }

/** One node: name index, kind, total ms, self ms, parent node index (-1 for the root). Parents always come before their children. */
export type FlameRow = [name: number, kind: FrameKind, total: number, self: number, parent: number]

export interface HotSpot {
  name: string
  kind: FrameKind
  self: number
  total: number
}

export interface FlameData {
  names: string[]
  rows: FlameRow[]
  totalMs: number
  threads: number
  samples: number
  hot: HotSpot[]
  /** Small branches were folded into their parent to keep the tree under the node cap. */
  truncated: boolean
}

export const MAX_FLAME_NODES = 20000
export const MAX_HOT_SPOTS = 1000
const YIELD_EVERY = 20000
const UNIT_TO_MS: Record<string, number> = { nanoseconds: 1e-6, microseconds: 1e-3, milliseconds: 1, seconds: 1000, none: 1 }

const IO_PATTERN = /^(System\.(IO|Net|Data|Threading\.Tasks\.Dataflow)|Microsoft\.(Data|EntityFrameworkCore)|Npgsql|MySql|StackExchange\.Redis|Dapper|Oracle|Mongo|RabbitMQ|Azure\.)/i
const FRAMEWORK_PATTERN = /^(System|Microsoft|Newtonsoft|Serilog|AutoMapper|MediatR|FluentValidation)\b/i
const RUNTIME_PATTERN = /^(\[|UNMANAGED|libcoreclr|coreclr|clrjit|libclrjit|ntdll|kernel32|libc\b|libpthread|Thread\b|Process\b|Runtime\b|JIT|GC\b|\(Non-Activition\)|Unknown)|\.dll!|\.so!|^(CORINFO|Dotnet|DOTNET)/i

export function classifyFrame(name: string): FrameKind {
  if (RUNTIME_PATTERN.test(name)) return 3
  if (IO_PATTERN.test(name)) return 2
  if (FRAMEWORK_PATTERN.test(name)) return 1
  return 0
}

interface Frame { name: string }
interface EventedProfile { type: 'evented'; name?: string; unit?: string; events: Array<{ type: string; frame: number; at: number }> }
interface SampledProfile { type: 'sampled'; name?: string; unit?: string; samples: number[][]; weights?: number[] }
export interface SpeedscopeFile { shared?: { frames?: Frame[] }; profiles?: Array<EventedProfile | SampledProfile> }

const yieldNow = (): Promise<void> => new Promise((resolve) => setImmediate(resolve))

class TreeBuilder {
  frame: number[] = [-1]
  parent: number[] = [-1]
  self: number[] = [0]
  private readonly children = new Map<number, number>()

  child(parent: number, frame: number): number {
    const key = parent * 4194304 + frame
    const found = this.children.get(key)
    if (found !== undefined) return found
    const id = this.frame.length
    this.frame.push(frame)
    this.parent.push(parent)
    this.self.push(0)
    this.children.set(key, id)
    return id
  }
}

export interface ParseProgress { (fraction: number): void }

/** Parses the file's frames and profiles. `yieldNow` runs every so many events, so a big trace never freezes the process that parses it. */
export async function parseSpeedscope(file: SpeedscopeFile, onProgress?: ParseProgress): Promise<FlameData> {
  const frames = file.shared?.frames ?? []
  const profiles = file.profiles ?? []
  const tree = new TreeBuilder()
  let samples = 0
  let work = 0
  const total = profiles.reduce((sum, p) => sum + (p.type === 'evented' ? p.events?.length ?? 0 : p.samples?.length ?? 0), 0) || 1
  const tick = async (): Promise<void> => {
    work += 1
    if (work % YIELD_EVERY !== 0) return
    onProgress?.(Math.min(1, work / total))
    await yieldNow()
  }
  for (const profile of profiles) {
    const scale = UNIT_TO_MS[profile.unit ?? 'milliseconds'] ?? 1
    if (profile.type === 'evented') {
      const stack: number[] = [0]
      let last: number | null = null
      for (const event of profile.events ?? []) {
        const at = event.at * scale
        if (last !== null && at > last) tree.self[stack[stack.length - 1]] += at - last
        last = at
        if (event.type === 'O') stack.push(tree.child(stack[stack.length - 1], event.frame))
        else if (event.type === 'C' && stack.length > 1) stack.pop()
        samples += 1
        await tick()
      }
    } else if (profile.type === 'sampled') {
      const list = profile.samples ?? []
      for (let i = 0; i < list.length; i++) {
        let node = 0
        for (const frame of list[i]) node = tree.child(node, frame)
        tree.self[node] += (profile.weights?.[i] ?? 1) * scale
        samples += 1
        await tick()
      }
    }
  }
  onProgress?.(1)
  return finish(tree, frames, profiles.length, samples)
}

function finish(tree: TreeBuilder, frames: Frame[], threads: number, samples: number): FlameData {
  const count = tree.frame.length
  const total = tree.self.slice()
  for (let i = count - 1; i > 0; i--) total[tree.parent[i]] += total[i]
  const hot = hotSpots(tree, total, frames)
  const { keep, truncated } = prune(total, tree.parent, MAX_FLAME_NODES)
  const remap = new Map<number, number>()
  const names: string[] = ['All threads']
  const nameIndex = new Map<number, number>()
  const rows: FlameRow[] = []
  for (let i = 0; i < count; i++) {
    if (!keep[i]) continue
    let name = 0
    let kind: FrameKind = 3
    if (i > 0) {
      const frame = tree.frame[i]
      const existing = nameIndex.get(frame)
      const label = frames[frame]?.name ?? `frame ${frame}`
      if (existing === undefined) {
        name = names.length
        names.push(label)
        nameIndex.set(frame, name)
      } else name = existing
      kind = classifyFrame(label)
    }
    remap.set(i, rows.length)
    rows.push([name, kind, round(total[i]), round(tree.self[i]), i === 0 ? -1 : (remap.get(tree.parent[i]) ?? 0)])
  }
  return { names, rows, totalMs: round(total[0]), threads, samples, hot, truncated }
}

const round = (value: number): number => Math.round(value * 1000) / 1000

/** Keeps the biggest `cap` nodes. A parent's total is never below its child's, so the kept set is always a connected tree. */
function prune(total: number[], parent: number[], cap: number): { keep: boolean[]; truncated: boolean } {
  const count = total.length
  const keep = new Array<boolean>(count).fill(true)
  if (count <= cap) return { keep, truncated: false }
  const sorted = total.slice(1).sort((a, b) => b - a)
  const threshold = sorted[cap - 2] ?? 0
  keep[0] = true
  for (let i = 1; i < count; i++) keep[i] = total[i] > threshold || (total[i] === threshold && threshold > 0)
  for (let i = 1; i < count; i++) if (keep[i] && !keep[parent[i]]) keep[i] = false
  let kept = keep.filter(Boolean).length
  for (let i = count - 1; i > 0 && kept > cap; i--) if (keep[i] && total[i] === threshold) { keep[i] = false; kept -= 1 }
  return { keep, truncated: true }
}

function hotSpots(tree: TreeBuilder, total: number[], frames: Frame[]): HotSpot[] {
  const count = tree.frame.length
  const byFrame = new Map<number, { self: number; total: number }>()
  const head = new Array<number>(count).fill(-1)
  const next = new Array<number>(count).fill(-1)
  for (let i = count - 1; i > 0; i--) {
    next[i] = head[tree.parent[i]]
    head[tree.parent[i]] = i
  }
  const active = new Map<number, number>()
  const stack: Array<{ node: number; child: number }> = [{ node: 0, child: head[0] }]
  const enter = (node: number): void => {
    const frame = tree.frame[node]
    const entry = byFrame.get(frame) ?? { self: 0, total: 0 }
    entry.self += tree.self[node]
    if (!active.get(frame)) entry.total += total[node]
    byFrame.set(frame, entry)
    active.set(frame, (active.get(frame) ?? 0) + 1)
  }
  while (stack.length > 0) {
    const top = stack[stack.length - 1]
    if (top.child === -1) {
      stack.pop()
      if (top.node > 0) active.set(tree.frame[top.node], (active.get(tree.frame[top.node]) ?? 1) - 1)
      continue
    }
    const node = top.child
    top.child = next[node]
    enter(node)
    stack.push({ node, child: head[node] })
  }
  const list: HotSpot[] = []
  for (const [frame, entry] of byFrame) {
    if (entry.self <= 0) continue
    const name = frames[frame]?.name ?? `frame ${frame}`
    list.push({ name, kind: classifyFrame(name), self: round(entry.self), total: round(entry.total) })
  }
  return list.sort((a, b) => b.self - a.self).slice(0, MAX_HOT_SPOTS)
}

import { api } from './api'
import { slowestPhases } from './slowPhases'
import { store } from './state'
import type { SlowReport } from '../shared/slowLog'

const SLOW_MS = 500
/** Long-animation-frame entries arrive after the frame ends, which can be after the long task's own entry. */
const FRAME_WAIT_MS = 150
const FRAMES_KEPT = 8

interface AnimationFrameTiming extends PerformanceEntry {
  styleAndLayoutStart: number
  scripts: { duration: number }[]
}

const supports = (type: string): boolean => PerformanceObserver.supportedEntryTypes.includes(type)

/** The style-and-layout and script time of the frame that held a task ending at `end`, when the browser reports it. */
export function frameTiming(frames: readonly AnimationFrameTiming[], start: number, end: number): SlowReport['frame'] {
  const frame = frames.find((entry) => entry.startTime <= end && entry.startTime + entry.duration >= start)
  if (!frame) return undefined
  const frameEnd = frame.startTime + frame.duration
  const styleAndLayoutMs = frame.styleAndLayoutStart > 0 ? Math.max(0, Math.round(frameEnd - frame.styleAndLayoutStart)) : 0
  const scriptMs = Math.round(frame.scripts.reduce((sum, script) => sum + script.duration, 0))
  return { styleAndLayoutMs, scriptMs }
}

/** Tells main when a task on the page ran for over half a second; main writes the line to the slow log, at most once per 10 seconds, and for a task of over a second adds the functions that ran. */
export function installSlowReport(): void {
  if (typeof PerformanceObserver === 'undefined' || !supports('longtask')) return
  let frames: AnimationFrameTiming[] = []
  if (supports('long-animation-frame')) {
    new PerformanceObserver((list) => {
      frames = [...frames, ...(list.getEntries() as AnimationFrameTiming[])].slice(-FRAMES_KEPT)
    }).observe({ type: 'long-animation-frame', buffered: false })
  }
  new PerformanceObserver((list) => {
    const worst = list.getEntries().reduce((a, b) => (b.duration > a.duration ? b : a))
    if (worst.duration < SLOW_MS) return
    const { view, panes, maximizedId } = store.state
    const attribution = (worst as PerformanceEntry & { attribution?: { containerType?: string; name?: string }[] }).attribution?.[0]
    const end = worst.startTime + worst.duration
    const report: SlowReport = {
      ms: worst.duration,
      view,
      detail: `${panes.length} panes${maximizedId ? ', one maximized' : ''}; ${attribution?.containerType ?? 'window'} ${attribution?.name ?? ''}`.trim(),
      phases: slowestPhases(end)
    }
    setTimeout(() => {
      const frame = frameTiming(frames, worst.startTime, end)
      api.reportSlow(frame ? { ...report, frame } : report)
    }, FRAME_WAIT_MS)
  }).observe({ type: 'longtask', buffered: false })
}

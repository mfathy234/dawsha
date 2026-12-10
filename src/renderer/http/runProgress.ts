import { RUN_MAX_STORED_STEPS, type RunProgress } from '../../shared/http/types'
import { tallySteps } from '../../shared/http/runTally'

export function mergeProgress(previous: RunProgress | null, next: RunProgress): RunProgress {
  if (!next.delta) return next
  const kept = previous && (previous.runId === next.runId || previous.runId === '') ? previous.steps : []
  return { ...next, delta: false, steps: [...kept, ...next.steps].slice(0, RUN_MAX_STORED_STEPS) }
}

export function progressTotals(progress: RunProgress): { completed: number; passed: number; failed: number } {
  const tally = tallySteps(progress.steps)
  return { completed: progress.completed ?? progress.steps.length, passed: progress.passed ?? tally.passed, failed: progress.failed ?? tally.failed }
}

import type { BuildProblem } from '../../../shared/debug'
import { resolveProblemFile } from '../../../shared/problems'
import type { RunProblem } from '../problemsPane'

type Listener = (configId: string, problems: readonly BuildProblem[]) => void

const latest = new Map<string, readonly BuildProblem[]>()
const listeners = new Set<Listener>()

/** The latest build problems of a configuration replace the earlier ones; an empty list clears them. */
export function reportBuildProblems(configId: string, problems: readonly BuildProblem[]): void {
  if (problems.length) latest.set(configId, [...problems])
  else latest.delete(configId)
  for (const listener of listeners) listener(configId, problems)
}

export function onBuildProblems(listener: Listener): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

export function buildProblemsOf(configId: string): readonly BuildProblem[] {
  return latest.get(configId) ?? []
}

export function allBuildProblems(): ReadonlyMap<string, readonly BuildProblem[]> {
  return latest
}

/** Build problems as Problems rows, with each file placed in the checkout; one outside it is listed without a link. */
export function buildRunProblems(folder: string | null): RunProblem[] {
  const out: RunProblem[] = []
  for (const problems of latest.values()) {
    for (const problem of problems) {
      out.push({
        severity: problem.severity, file: problem.file, line: problem.line, column: problem.column, message: problem.message, source: 'dotnet',
        ...(problem.code ? { code: problem.code } : {}), path: folder ? resolveProblemFile(problem.file, folder, folder) : null
      })
    }
  }
  return out
}

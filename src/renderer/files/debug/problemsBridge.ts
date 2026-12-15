import type { BuildProblem } from '../../../shared/debug'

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

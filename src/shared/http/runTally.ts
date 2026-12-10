import type { RunStep } from './types'

export interface RunTally {
  passed: number
  failed: number
}

export const tallyStep = (step: RunStep): RunTally => ({
  passed: step.tests.filter((test) => test.passed).length,
  failed: step.tests.filter((test) => !test.passed).length + (step.error || (step.status !== null && step.status >= 400 && step.tests.length === 0) ? 1 : 0)
})

export const tallySteps = (steps: readonly RunStep[]): RunTally => steps.reduce((sum, step) => {
  const one = tallyStep(step)
  return { passed: sum.passed + one.passed, failed: sum.failed + one.failed }
}, { passed: 0, failed: 0 })

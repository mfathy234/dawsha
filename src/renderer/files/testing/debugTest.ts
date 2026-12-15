import type { TestCase } from '../../../shared/testingIpc'

export interface DebugTestConfig {
  folder: string
  framework: TestCase['framework']
  tests: TestCase[]
}

/** True when the debugger started; false or a sentence when it did not, the sentence saying why. */
export type DebugTestResult = boolean | string
export type DebugTestHandler = (config: DebugTestConfig) => Promise<DebugTestResult> | DebugTestResult

let handler: DebugTestHandler | null = null

/** The debug area registers here; without a handler "Debug test" says so instead of doing nothing. */
export function setDebugTestHandler(next: DebugTestHandler | null): void {
  handler = next
}

export function hasDebugTestHandler(): boolean {
  return handler !== null
}

export async function debugTest(config: DebugTestConfig): Promise<DebugTestResult> {
  return handler ? handler(config) : false
}

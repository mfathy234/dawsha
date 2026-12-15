import type { TestCase } from '../../../shared/testingIpc'

export interface DebugTestConfig {
  folder: string
  framework: TestCase['framework']
  tests: TestCase[]
}

export type DebugTestHandler = (config: DebugTestConfig) => Promise<boolean> | boolean

let handler: DebugTestHandler | null = null

/** The debug area registers here; until its work is merged, "Debug test" says so instead of doing nothing. */
export function setDebugTestHandler(next: DebugTestHandler | null): void {
  handler = next
}

export function hasDebugTestHandler(): boolean {
  return handler !== null
}

export async function debugTest(config: DebugTestConfig): Promise<boolean> {
  return handler ? handler(config) : false
}

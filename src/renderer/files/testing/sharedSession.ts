import { TestSession } from './testSession'

let shared: TestSession | null = null

/** The Tests side view and the Test results panel read one session, so a run shows in both. */
export function testSession(folder: () => string | null): TestSession {
  shared ??= new TestSession({ folder })
  return shared
}

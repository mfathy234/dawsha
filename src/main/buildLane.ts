/** A per-key async lock: builds of one project take turns so a test build never fights a running app for bin/obj. */
const tails = new Map<string, Promise<void>>()

export type Release = () => void

export function acquireBuildLane(key: string): Promise<Release> {
  const previous = tails.get(key) ?? Promise.resolve()
  let release: Release = () => undefined
  const mine = new Promise<void>((resolve) => { release = resolve })
  const tail = previous.then(() => mine)
  tails.set(key, tail)
  void tail.then(() => { if (tails.get(key) === tail) tails.delete(key) })
  return previous.then(() => release)
}

export async function withBuildLane<T>(key: string, work: () => Promise<T>): Promise<T> {
  const release = await acquireBuildLane(key)
  try {
    return await work()
  } finally {
    release()
  }
}

export function buildLaneBusy(key: string): boolean {
  return tails.has(key)
}

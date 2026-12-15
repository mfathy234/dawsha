export type Release = () => void

const normalize = (key: string): string => {
  const slashed = key.replace(/\\/g, '/').replace(/\/+$/, '')
  return process.platform === 'linux' ? slashed : slashed.toLowerCase()
}

/** A per-key async lock: builds of one checkout take turns, so run, debug, watch and test never fight over bin/obj. */
export function createBuildLane() {
  const tails = new Map<string, Promise<void>>()
  return {
    async acquire(key: string): Promise<Release> {
      const name = normalize(key)
      const previous = tails.get(name) ?? Promise.resolve()
      let release!: () => void
      const mine = new Promise<void>((resolve) => { release = resolve })
      const tail = previous.then(() => mine)
      tails.set(name, tail)
      void tail.then(() => { if (tails.get(name) === tail) tails.delete(name) })
      await previous
      let done = false
      return () => { if (!done) { done = true; release() } }
    },
    async run<T>(key: string, job: () => Promise<T>): Promise<T> {
      const release = await this.acquire(key)
      try { return await job() } finally { release() }
    },
    busy: (key: string): boolean => tails.has(normalize(key))
  }
}
export type BuildLane = ReturnType<typeof createBuildLane>

/** The one lane of the app: the run service and the test service both build through it. */
export const buildLane: BuildLane = createBuildLane()

export const acquireBuildLane = (key: string): Promise<Release> => buildLane.acquire(key)
export const withBuildLane = <T>(key: string, work: () => Promise<T>): Promise<T> => buildLane.run(key, work)
export const buildLaneBusy = (key: string): boolean => buildLane.busy(key)

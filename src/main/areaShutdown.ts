type Disposal = () => unknown

const disposals: Array<{ name: string; run: () => Promise<void> }> = []

/** Registers what an area stops once a quit is confirmed; nothing runs when the quit is cancelled. */
export function onAreaShutdown(name: string, run: Disposal): void {
  disposals.push({ name, run: async () => { await run() } })
}

/** The registered stops, each bounded by the caller's own timeout. */
export function areaShutdowns(): ReadonlyArray<readonly [string, () => Promise<void>]> {
  return disposals.map((entry) => [entry.name, entry.run] as const)
}

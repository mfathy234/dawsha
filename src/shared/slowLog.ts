export interface SlowReport {
  /** How long the page's task ran. */
  ms: number
  /** The view that was open, such as "grid". */
  view: string
  /** What the page could tell about the task: its attribution, or the panes that were open. */
  detail: string
  /** The functions that ran during the task, when the page could sample them. */
  profile?: { self: { frame: string; ms: number }[]; inclusive: { frame: string; ms: number }[]; native?: number; idle?: number }
  /** From the browser's long-animation-frame timing: how much of the frame went to style and layout, and to scripts. */
  frame?: { styleAndLayoutMs: number; scriptMs: number }
  /** The slowest named steps the page ran just before. */
  phases?: { name: string; ms: number }[]
}

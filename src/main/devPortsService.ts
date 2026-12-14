import { createDevPorts } from './devPorts'

/** Dawsha's one dev-ports reader. The terminal roots come from the pty manager once it exists. */
let roots: () => { tabId: string; pid: number }[] = () => []
export const useDevPortRoots = (source: typeof roots): void => { roots = source }
export const devPorts = createDevPorts({ roots: () => roots() })

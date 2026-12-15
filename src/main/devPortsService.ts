import { createDevPorts } from './devPorts'

/** Dawsha's one dev-ports reader. The terminal roots come from the pty manager once it exists. */
let roots: () => { tabId: string; pid: number }[] = () => []
export const useDevPortRoots = (source: typeof roots): void => { roots = source }
let runs: () => import('../shared/devPorts').RunPortRoot[] = () => []
export const useRunPortRoots = (source: typeof runs): void => { runs = source }
export const devPorts = createDevPorts({ roots: () => roots(), runs: () => runs() })

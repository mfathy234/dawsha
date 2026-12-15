import type { Monaco } from './runtime'

let loading: Promise<Monaco> | null = null

/** Monaco and its worker load the first time an editor is mounted: never at startup, never when Files opens. */
export function loadMonaco(): Promise<Monaco> {
  loading ??= import('./runtime').then(async (runtime) => {
    await runtime.languagesReady
    return runtime.monaco
  }).catch((error: Error) => {
    loading = null
    throw error
  })
  return loading
}

export const monacoLoaded = (): boolean => loading !== null

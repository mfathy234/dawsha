export const debounced = (action: () => void, ms = 150): (() => void) => {
  let timer: number | undefined
  return () => {
    window.clearTimeout(timer)
    timer = window.setTimeout(action, ms)
  }
}

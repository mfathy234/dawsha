import { h } from '../../dom'

/**
 * Shows a view in the editor area: it covers the editor stage (which keeps its state underneath) until the returned function is called.
 * Needs no change to the Files view; it only adds one child to `.files-stage`.
 */
export function mountOverTheStage(view: HTMLElement, onEscape?: () => void): () => void {
  const stage = document.querySelector<HTMLElement>('.files-stage')
  const layer = h('div', { class: 'files-stage-overlay', id: 'files-stage-overlay' }, view)
  const onKey = (event: KeyboardEvent): void => {
    if (event.key !== 'Escape' || !onEscape || document.querySelector('.overlay:not(.leaving)')) return
    event.stopPropagation()
    onEscape()
  }
  layer.addEventListener('keydown', onKey)
  ;(stage ?? document.body).append(layer)
  stage?.classList.add('has-overlay')
  return () => {
    layer.remove()
    if (!stage?.querySelector('.files-stage-overlay')) stage?.classList.remove('has-overlay')
  }
}

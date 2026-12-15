import { h } from '../../dom'

/** Shows the Profiler in the editor area: it covers the editor stage (which keeps its state underneath) until the returned function is called. */
export function mountProfilerStage(view: HTMLElement, onEscape: () => void): () => void {
  const stage = document.querySelector<HTMLElement>('.files-stage')
  const layer = h('div', { class: 'prof-stage-overlay', id: 'files-prof-overlay' }, view)
  layer.addEventListener('keydown', (event) => {
    if (event.key !== 'Escape' || document.querySelector('.overlay:not(.leaving)')) return
    event.stopPropagation()
    onEscape()
  })
  ;(stage ?? document.body).append(layer)
  stage?.classList.add('has-overlay')
  return () => {
    layer.remove()
    if (!stage?.querySelector('.files-stage-overlay, .prof-stage-overlay')) stage?.classList.remove('has-overlay')
  }
}

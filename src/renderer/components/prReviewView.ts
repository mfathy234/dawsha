import { showView } from '../actions'
import { devops, unwrap } from '../devops/client'
import { deliveryButton, pipelineText } from '../devops/deliveryFeed'
import { h } from '../dom'
import type { AppState } from '../state'

export class PrReviewViewComponent {
  readonly el = h('main', { class: 'delivery-view', 'aria-label': 'Pull request review', hidden: true })
  private loaded: AppState['pullRequestReview'] = null
  private readonly content = h('div', {})

  constructor() {
    this.el.append(h('header', { class: 'delivery-header' }, h('h1', {}, 'Pull request review'),
      deliveryButton('Back', () => showView(this.loaded?.returnView ?? 'work'))), this.content)
  }

  update(state: AppState): void {
    this.el.hidden = state.view !== 'pr-review'
    if (this.el.hidden || !state.pullRequestReview || this.loaded === state.pullRequestReview) return
    this.loaded = state.pullRequestReview
    const loaded = this.loaded
    this.content.replaceChildren(h('p', { role: 'status' }, 'Loading pull request…'))
    void unwrap(devops().pullRequest(loaded.ref)).then(pr => {
      if (this.loaded !== loaded) return
      this.content.replaceChildren(h('h2', {}, pr.title), h('p', {}, pr.description), pipelineText(pr.pipeline))
    }, (error: Error) => {
      if (this.loaded === loaded) this.content.replaceChildren(h('p', { role: 'alert' }, error.message))
    })
  }
}

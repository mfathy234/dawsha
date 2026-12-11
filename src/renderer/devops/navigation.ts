import type { PrRef } from '../../shared/devops'
import { store, type View } from '../state'

export function openPullRequest(ref: PrRef, returnView: View = 'work', externalUrl?: string): void {
  store.patch({ view: 'pr-review', pullRequestReview: { ref, returnView, externalUrl } })
}

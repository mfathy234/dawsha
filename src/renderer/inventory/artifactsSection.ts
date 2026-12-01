import type { ArtifactEntry } from '../../shared/chatInventory'
import { isArtifactUrl } from '../../shared/inventoryArtifacts'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { quiet } from './todoSection'
import { INVENTORY_TEXT } from './inventoryText'

export interface ArtifactsActions {
  open(artifact: ArtifactEntry): void
  menu(artifact: ArtifactEntry, anchor: HTMLElement): void
}

const fileName = (path: string): string => path.split(/[\\/]/).filter(Boolean).pop() ?? ''

/** The title the page was published with, else the file it came from. */
export const artifactName = (artifact: ArtifactEntry): string => artifact.title || fileName(artifact.file) || INVENTORY_TEXT.untitledArtifact

/** One row per published page, newest first. A row opens the page in the browser; its menu copies the link or opens the file. */
export function artifactsBody(artifacts: readonly ArtifactEntry[], actions: ArtifactsActions): Node[] {
  if (artifacts.length === 0) return [quiet(INVENTORY_TEXT.noArtifacts)]
  return [
    h(
      'ul',
      { class: 'inv-artifacts' },
      ...artifacts.map((artifact) => {
        const name = artifactName(artifact)
        const openable = isArtifactUrl(artifact.url) && !artifact.deleted
        const more: HTMLButtonElement = h(
          'button',
          { class: 'inv-artifact-more', type: 'button', 'aria-haspopup': 'menu', 'aria-label': INVENTORY_TEXT.artifactActions(name), onClick: () => actions.menu(artifact, more) },
          icon(ICONS.more)
        )
        return h(
          'li',
          { class: `inv-artifact${artifact.deleted ? ' deleted' : ''}`, 'data-inv-item': `a:${artifact.key}`, 'data-inv-sig': `${artifact.publishes}:${artifact.failed}:${artifact.deleted}:${artifact.title}` },
          h(
            'button',
            { class: 'inv-artifact-open', type: 'button', disabled: !openable, title: artifact.url || artifact.file, 'aria-label': INVENTORY_TEXT.artifactOpen(name), 'data-inv-focus': `a:${artifact.key}`, onClick: () => actions.open(artifact) },
            h('span', { class: 'inv-artifact-text' },
              h('span', { class: 'inv-artifact-title', dir: 'auto' }, name),
              artifact.publishes > 1 ? h('span', { class: 'inv-artifact-meta' }, INVENTORY_TEXT.artifactUpdated(artifact.publishes)) : null
            ),
            artifact.failed ? h('span', { class: 'inv-tag danger' }, INVENTORY_TEXT.failedTag) : null,
            artifact.deleted ? h('span', { class: 'inv-tag' }, INVENTORY_TEXT.artifactDeleted) : null
          ),
          more
        )
      })
    )
  ]
}

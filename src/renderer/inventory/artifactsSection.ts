import type { ArtifactEntry } from '../../shared/chatInventory'
import { isArtifactUrl } from '../../shared/inventoryArtifacts'
import { h } from '../dom'
import { ICONS } from '../icons'
import { clock } from './connectorsSection'
import { empty, lead, leadIcon, moreButton, rowMeta, rowName, textColumn } from './inventoryRows'
import { INVENTORY_TEXT } from './inventoryText'

export interface ArtifactsActions {
  open(artifact: ArtifactEntry): void
  menu(artifact: ArtifactEntry, anchor: HTMLElement): void
}

const fileName = (path: string): string => path.split(/[\\/]/).filter(Boolean).pop() ?? ''

/** The title the page was published with, else the file it came from. */
export const artifactName = (artifact: ArtifactEntry): string => artifact.title || fileName(artifact.file) || INVENTORY_TEXT.untitledArtifact

const timeOf = (at: number): string => (at > 0 ? clock(at) : '')

/** Updated 3 times, last 14:20; or the quiet words for a failed publish and a deleted page. */
function metaText(artifact: ArtifactEntry): string {
  const time = timeOf(artifact.lastAt)
  if (artifact.deleted) return INVENTORY_TEXT.artifactDeletedAt(time)
  if (artifact.failed) return INVENTORY_TEXT.artifactFailedAt(time)
  return artifact.publishes > 1 ? INVENTORY_TEXT.artifactUpdated(artifact.publishes, time) : INVENTORY_TEXT.artifactPublished(time)
}

/** One row per published page, newest first. A row opens the page in the browser; its menu copies the link or opens the file. */
export function artifactsBody(artifacts: readonly ArtifactEntry[], actions: ArtifactsActions): Node[] {
  if (artifacts.length === 0) return [empty(INVENTORY_TEXT.noArtifacts)]
  return [
    h(
      'ul',
      { class: 'inv-rw-list inv-artifacts' },
      ...artifacts.map((artifact) => {
        const name = artifactName(artifact)
        const openable = isArtifactUrl(artifact.url) && !artifact.deleted
        const more: HTMLButtonElement = moreButton('inv-artifact-more', INVENTORY_TEXT.artifactActions(name), () => actions.menu(artifact, more))
        const mark = artifact.failed && !artifact.deleted ? leadIcon(ICONS.linkDropped, 'warn', INVENTORY_TEXT.artifactFailedAt('')) : leadIcon(ICONS.layout)
        return h(
          'li',
          { class: `inv-artifact${artifact.deleted ? ' deleted dn' : ''}`, 'data-inv-item': `a:${artifact.key}`, 'data-inv-sig': `${artifact.publishes}:${artifact.failed}:${artifact.deleted}:${artifact.title}` },
          h(
            'button',
            { class: 'inv-artifact-open inv-rw', type: 'button', disabled: !openable, title: artifact.url || artifact.file, 'aria-label': INVENTORY_TEXT.artifactOpen(name), 'data-inv-focus': `a:${artifact.key}`, onClick: () => actions.open(artifact) },
            lead(mark),
            textColumn(rowName(name, artifact.deleted ? 'reg' : ''), rowMeta(metaText(artifact)))
          ),
          more
        )
      })
    )
  ]
}

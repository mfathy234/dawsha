import { normalizeFolder } from '../../shared/folderKey'
import type { CheckoutGroup } from '../../shared/allSessions'
import type { FilesCheckout } from '../../shared/filesWorkspace'
import type { GitFileEntry } from '../../shared/gitStatus'
import type { UntrackedFolder } from '../../shared/gitIgnore'
import type { LinkedRepo } from '../../shared/linkedRepos'
import type { FileDoc } from './fileDoc'
import type { FilesTarget } from './filesActions'
import type { TabRef } from './filesState'
import type { TouchMap } from './sessionTouch'

export interface ReviewState {
  viewed: Set<string>
  note: string
  current: string | null
  scope: 'checkout' | 'all'
  groups: CheckoutGroup[] | null
}

/** One checkout's open tabs and documents. Lives as long as the app, so coming back to a checkout finds its tabs. */
export interface DocSet {
  projectId: string
  folder: string
  docs: Map<string, FileDoc>
  tabs: TabRef[]
  active: string | null
  openFolders: Set<string>
  /** The file shown in the second editor group, if it is open. */
  side: string | null
  /** The project's place inside its git repository ("" at the root). File paths are repo-relative. */
  prefix: string
  review: ReviewState
}

/** What the Files view knows right now. Every controller reads it; the shell and the data controllers write it. */
export class FilesModel {
  visible = false
  target: FilesTarget | null = null
  readonly sets = new Map<string, DocSet>()
  set: DocSet | null = null
  touches: TouchMap = new Map()
  touchesLoaded = false
  loadedKey = ''
  /** The checkout a switch is still opening: the menu marks it as the choice, so picking the old one again cancels the switch. */
  pending: FilesTarget | null = null
  checkouts: FilesCheckout[] = []
  isGit = true
  statusFiles: GitFileEntry[] = []
  newFolders: UntrackedFolder[] = []
  linked: LinkedRepo[] = []
  linkedKey = ''
  watchFailed = false
  deletionPending = false
  flash = ''

  active(): FileDoc | null {
    const set = this.set
    return set?.active ? set.docs.get(set.active) ?? null : null
  }

  currentCheckout(): FilesCheckout | undefined {
    const target = this.target
    return target ? this.checkouts.find((entry) => normalizeFolder(entry.folder) === normalizeFolder(target.folder)) : undefined
  }
}

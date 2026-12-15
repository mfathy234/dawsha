import { registerSideView } from '../sideViewRegistry'
import { onDiskConflict } from '../editorHooks'
import { ConflictLens } from '../history/conflictLens'
import { openMergeView } from '../history/mergeView'
import { TimelineView } from '../history/timelineView'

registerSideView({
  id: 'history',
  order: 30,
  create: (host) => {
    new ConflictLens(host)
    onDiskConflict((doc) => void openMergeView(doc))
    return new TimelineView(host)
  }
})

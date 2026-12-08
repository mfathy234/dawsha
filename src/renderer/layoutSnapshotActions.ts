import { api } from './api'
import { chooseLayoutSnapshot } from './components/layoutSnapshotDialog'
import { toast } from './components/toast'
import { openLayoutFromUi } from './layoutActions'

export async function restoreEarlierLayout(): Promise<void> {
  try {
    const snapshots = await api.listLayoutSnapshots()
    if (snapshots.length === 0) return toast('No earlier layouts yet. Open panes are saved every 15 minutes.', 'info')
    const snapshot = await chooseLayoutSnapshot(snapshots)
    if (!snapshot) return
    await openLayoutFromUi({
      ...snapshot.workspace, id: `snapshot-${snapshot.at}`, createdAt: snapshot.at,
      name: `Layout from ${new Date(snapshot.at).toLocaleString()}`
    })
  } catch (error) { toast((error as Error).message || 'Could not read earlier layouts.') }
}

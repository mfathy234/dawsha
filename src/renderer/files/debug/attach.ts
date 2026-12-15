import { toast } from '../../components/toast'
import { EditorBridge, type BridgeDoc } from './editorBridge'
import { relativeToFolder, runtime, type DebugHostHooks } from './runtime'
import { restartLatest, runConfiguration } from './runApi'
import { RunBar } from './runBar'
import { debugStore } from './store'
import './debug.css'

export interface DebugAttachment {
  bar: HTMLElement
  setVisible(visible: boolean): void
  setFolder(folder: string | null): void
  docChanged(doc: BridgeDoc): void
}

/** Joins the debug feature to the Files view: builds the run bar, listens for Hot Reload and for a missing debugger, and feeds editors to the bridge. */
export function attachDebug(hooks: DebugHostHooks): DebugAttachment {
  const bridge = new EditorBridge({ relative: relativeToFolder, runEntry: (id, mode) => void runConfiguration(id, mode) })
  runtime.host = hooks
  runtime.bridge = bridge
  const bar = new RunBar({ visible: hooks.visible, showPanel: hooks.showPanel })
  debugStore.start()
  debugStore.onHot((event) => {
    if (event.outcome === 'applied') toast(event.message || 'Hot Reload applied the change.', 'info')
    else if (event.outcome === 'cannot-apply') toast(event.message || 'Hot Reload cannot apply this change.', 'info', { label: 'Restart', run: () => void restartLatest() })
  })
  window.addEventListener('dawsha:debugger-missing', () => hooks.showDebugView())
  return {
    bar: bar.el,
    setVisible: (visible) => {
      bar.setVisible()
      if (visible) void debugStore.loadConfigs()
    },
    setFolder: (folder) => void debugStore.setFolder(folder),
    docChanged: (doc) => bridge.attach(doc)
  }
}

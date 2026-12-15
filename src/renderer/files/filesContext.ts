import type { RunCommandsPanel } from '../components/runCommandsPanel'
import type { FilesViewComponent } from '../components/filesView'
import type { BottomPanel } from './bottomPanel'
import type { CodeNavigator } from './navigation'
import type { CodeTools } from './codeTools'
import type { DocHooks } from './fileDoc'
import type { Explorer } from './explorer'
import type { FilesBar } from './filesBar'
import type { FileActions } from './filesFileActions'
import type { FilesInspector } from './filesInspector'
import type { FilesMenus } from './filesMenus'
import type { FilesModel } from './filesModel'
import type { FilesReview } from './filesReview'
import type { FilesStage } from './filesStage'
import type { FilesStatus } from './filesStatus'
import type { FilesTabs } from './filesTabs'
import type { FilesTreeHost } from './filesTreeHost'
import type { PreviewPane } from './previewPane'
import type { SideGroup } from './sideGroup'

/** Everything a controller may reach. Built once by the shell, filled in before the first event, so controllers only read it when they run. */
export interface FilesContext {
  m: FilesModel
  el: HTMLElement
  main: HTMLElement
  header: HTMLElement
  shell: FilesViewComponent
  docHooks: DocHooks
  runPanel: RunCommandsPanel
  panel: BottomPanel
  explorer: Explorer
  bar: FilesBar
  preview: PreviewPane
  nav: CodeNavigator
  tools: CodeTools
  tabs: FilesTabs
  review: FilesReview
  menus: FilesMenus
  actions: FileActions
  status: FilesStatus
  stage: FilesStage
  inspector: FilesInspector
  tree: FilesTreeHost
  group: SideGroup
}

import { closePane, launch, persistWorkspace } from '../actions'
import { choosePaneFolder } from '../restoreFolder'
import { paneById, store } from '../state'
import { h } from '../dom'
import { toast } from './toast'
import { restoreResumeFlags } from '../../shared/sessionRestore'
import './missingFolder.css'

export class MissingFolderNotice {
  private readonly path = h('p', { class: 'missing-folder-path' })
  readonly el: HTMLElement

  constructor(private readonly paneId: string) {
    this.el = h('div', { class: 'missing-folder', role: 'status', hidden: true },
      h('h3', {}, 'Folder not found'), this.path,
      h('p', {}, 'Choose its new location to resume this session, or close the pane.'),
      h('div', { class: 'missing-folder-actions' },
        h('button', { class: 'btn primary', type: 'button', onClick: () => void this.choose() }, 'Choose folder'),
        h('button', { class: 'btn ghost', type: 'button', onClick: () => void closePane(paneId) }, 'Close')))
  }

  update(): void {
    const folder = paneById(store.state, this.paneId)?.missingFolder
    this.el.hidden = !folder
    this.path.textContent = folder ?? ''
  }

  private async choose(): Promise<void> {
    try {
      const ids = await choosePaneFolder(this.paneId)
      persistWorkspace()
      this.resume(ids)
    } catch (error) { toast((error as Error).message || 'Could not choose this folder.') }
  }

  private resume(ids: string[]): void {
    const panes = store.state.panes.filter(pane => ids.includes(pane.id))
    const tabs = panes.flatMap(pane => pane.tabs.map(tab => ({ pane, tab })))
    const resume = restoreResumeFlags(tabs.map(({ pane, tab }) => ({
      agent: tab.agent, sessionId: tab.sessionId,
      folder: pane.folder ?? store.state.settings.projects.find(project => project.id === pane.projectId)?.folder ?? ''
    })))
    tabs.forEach(({ pane, tab }, index) => {
      if (tab.status !== 'running') void launch(pane.id, tab.id, resume[index])
    })
  }
}

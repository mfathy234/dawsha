import { h } from '../../dom'
import { confirmDialog } from '../../components/dialogs'
import type { LspLanguage } from '../../../shared/lsp'
import type { LspApi, LspWorkspaceTypescript } from '../../../shared/lspIpc'
import { noticeFor } from './lspNotice'
import type { LspStore } from './lspStore'

/** The banner for a language whose server is missing, loading or stopped; empty while all is well. It reads the store, so callers only mount it. */
export class ServerNotice {
  readonly el: HTMLElement
  private off: (() => void) | null = null
  private busy = new Set<LspLanguage>()
  private workspace = new Map<string, LspWorkspaceTypescript>()
  private asked = new Set<string>()

  constructor(private readonly store: LspStore, private readonly api: () => LspApi, private readonly folder: () => string | null, id = 'lsp-notices') {
    this.el = h('div', { class: 'lsp-notices', id })
  }

  attach(): void {
    this.off ??= this.store.subscribe((event) => { if (event.kind === 'state') this.render() })
    this.render()
  }

  detach(): void {
    this.off?.()
    this.off = null
  }

  render(): void {
    const folder = this.folder()
    const banners = folder ? this.store.statesIn(folder).flatMap((state) => {
      const notice = noticeFor(state)
      return notice ? [this.banner(folder, state.language, notice)] : []
    }) : []
    const own = folder && this.store.statesIn(folder).some((state) => state.language === 'typescript') ? this.workspaceBanner(folder) : null
    this.el.replaceChildren(...banners, ...(own ? [own] : []))
  }

  private workspaceBanner(folder: string): HTMLElement | null {
    if (!this.asked.has(folder)) {
      this.asked.add(folder)
      void this.api().workspaceTypescript(folder, 'status').then((status) => { this.workspace.set(folder, status); this.render() }).catch(() => undefined)
    }
    const status = this.workspace.get(folder)
    if (!status?.path) return null
    const path = status.path
    const buttons = status.approved
      ? [h('button', { class: 'btn small', type: 'button', id: 'lsp-workspace-revoke', onClick: () => void this.choose(folder, 'revoke', path) }, 'Use the bundled TypeScript')]
      : [h('button', { class: 'btn small', type: 'button', id: 'lsp-workspace-approve', onClick: () => void this.choose(folder, 'approve', path) }, "Use this workspace's TypeScript")]
    return h('div', { class: 'lsp-notice lsp-notice-loading', role: 'status', 'data-language': 'typescript', id: 'lsp-workspace-notice' },
      h('div', { class: 'lsp-notice-text' },
        h('b', {}, status.approved ? "Running this workspace's TypeScript" : 'This project has its own TypeScript'),
        h('small', {}, status.approved ? path : `The editor uses its bundled TypeScript. Switching runs ${path}, which belongs to the project.`)),
      h('div', { class: 'lsp-notice-actions' }, ...buttons))
  }

  private async choose(folder: string, action: 'approve' | 'revoke', path: string): Promise<void> {
    if (action === 'approve') {
      const ok = await confirmDialog({ title: "Use this workspace's TypeScript?", body: `The language server will run the code in ${path}. Only continue if you trust this project.`, confirmLabel: 'Run it', danger: false })
      if (!ok) return
    }
    this.workspace.set(folder, await this.api().workspaceTypescript(folder, action))
    const file = this.store.pathFor(folder, 'typescript')
    if (file) await this.api().restart(folder, file)
    this.render()
  }

  private banner(folder: string, language: LspLanguage, notice: NonNullable<ReturnType<typeof noticeFor>>): HTMLElement {
    const working = this.busy.has(language)
    const buttons = notice.actions.map((action) => h('button', {
      class: action === 'install' ? 'btn small primary' : 'btn small', type: 'button', disabled: working,
      onClick: () => void this.act(folder, language, action)
    }, action === 'install' ? (working ? 'Installing' : 'Install') : 'Restart'))
    return h('div', { class: `lsp-notice lsp-notice-${notice.kind}`, role: 'status', 'data-language': language },
      h('div', { class: 'lsp-notice-text' }, h('b', {}, notice.title), h('small', {}, notice.body)),
      ...(buttons.length ? [h('div', { class: 'lsp-notice-actions' }, ...buttons)] : []))
  }

  private async act(folder: string, language: LspLanguage, action: 'install' | 'restart'): Promise<void> {
    const path = this.store.pathFor(folder, language)
    this.busy.add(language)
    this.render()
    try {
      if (action === 'install') {
        const result = await this.api().install()
        if (result.ok && path) await this.api().restart(folder, path)
      } else if (path) await this.api().restart(folder, path)
    } finally {
      this.busy.delete(language)
      this.render()
    }
  }
}

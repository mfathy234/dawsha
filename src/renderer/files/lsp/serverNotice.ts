import { h } from '../../dom'
import type { LspLanguage } from '../../../shared/lsp'
import type { LspApi } from '../../../shared/lspIpc'
import { noticeFor } from './lspNotice'
import type { LspStore } from './lspStore'

/** The banner for a language whose server is missing, loading or stopped; empty while all is well. It reads the store, so callers only mount it. */
export class ServerNotice {
  readonly el: HTMLElement
  private off: (() => void) | null = null
  private busy = new Set<LspLanguage>()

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
    this.el.replaceChildren(...banners)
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

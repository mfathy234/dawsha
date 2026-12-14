import { DEVOPS_REFRESH_MINUTES, providerLabel, type AccountStatus, type DevopsProject, type DevopsSettings } from '../../shared/devops'
import { saveSettings } from '../actions'
import { api } from '../api'
import { accountText, devops, unwrap } from '../devops/client'
import { h } from '../dom'
import { selectMenu } from './selectMenu'
import { store } from '../state'
import { confirmDialog, promptDialog } from './dialogs'
import { toast } from './toast'
import './connectedAccounts.css'

export class ConnectedAccountsPanel {
  readonly el = h('section', { class: 'connected-accounts', 'aria-label': 'DevOps connections' })
  private accounts: AccountStatus[] = []
  private projects: DevopsProject[] = []
  private loading = false
  private initialized = false
  private error = ''
  private checkedAt: number | null = null
  private settings: DevopsSettings = { refreshMinutes: 5, hiddenProjectIds: [] }
  private projectKey = ''
  private signature = ''

  activate(settings: DevopsSettings): void {
    this.settings = settings
    const key = JSON.stringify(store.state.settings.projects.map(project => [project.id, project.folder, project.name]))
    if (!this.initialized || this.projectKey !== key) {
      this.projectKey = key
      this.initialized = true
      void this.check()
    }
    this.render()
  }

  private async check(): Promise<void> {
    if (this.loading) return
    this.loading = true
    this.error = ''
    this.render()
    try {
      const provider = devops()
      this.accounts = await unwrap(provider.accounts())
      this.projects = await unwrap(provider.projects())
      this.checkedAt = Date.now()
    } catch (error) {
      this.error = (error as Error).message
    } finally {
      this.loading = false
      this.render()
    }
  }

  private update(change: (old: DevopsSettings) => DevopsSettings): void {
    const devops = change(store.state.settings.devops)
    store.set(state => ({ ...state, settings: { ...state.settings, devops } }))
    void saveSettings({ devops })
  }

  private async token(account: AccountStatus): Promise<void> {
    const scope = account.org ? `${account.host}/${account.org}` : account.host
    const token = await promptDialog({
      title: `Use a token for ${providerLabel(account.provider)}${account.org ? ` / ${account.org}` : ''}`,
      label: 'Personal access token',
      secret: true,
      hint: `Dawsha encrypts this token with your system credential store for ${scope}.`,
      confirmLabel: 'Check and save token',
      validate: value => !value.trim() || /\s/.test(value.trim()) ? 'Enter a personal access token.' : null
    })
    if (!token) return
    try {
      const next = await unwrap(devops().saveToken(account.provider, account.host, token, account.org))
      if (next.state !== 'connected') {
        toast(accountText(next))
        return
      }
      this.accounts = this.accounts.map(entry => entry === account ? next : entry)
      this.checkedAt = Date.now()
      this.render()
    } catch (error) {
      toast((error as Error).message)
    }
  }

  private async removeToken(account: AccountStatus): Promise<void> {
    const scope = account.org ? `${account.host}/${account.org}` : account.host
    if (!await confirmDialog({ title: `Remove saved token for ${scope}?`, body: 'Dawsha will use the CLI connection for this account after removal.',
      confirmLabel: 'Remove saved token' })) return
    try {
      await unwrap(devops().removeToken(account.provider, account.host, account.org))
      await this.check()
    } catch (error) {
      toast((error as Error).message)
    }
  }

  private accountRow(account: AccountStatus): HTMLElement {
    const name = providerLabel(account.provider)
    const scope = account.org ?? (account.provider === 'github' && account.host !== 'github.com' ? account.host : '')
    return h('div', { class: 'set-row connected-account-row', 'data-provider': account.provider },
      h('div', { class: 'set-main' },
        h('div', { class: 'set-name' }, name, scope ? ` / ${scope}` : ''),
        h('p', { class: `hint connected-state-${account.state}` }, accountText(account)),
        account.command ? h('code', {}, account.command) : null,
        this.checkedAt ? h('p', { class: 'hint' }, `Last checked at ${new Date(this.checkedAt).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })}`) : null),
      h('div', { class: 'set-control connected-actions' },
        account.command ? h('button', { type: 'button', class: 'btn ghost small', onClick: () => {
          void api.writeClipboard(account.command!).then(() => toast('Command copied.', 'info'), () => toast('Could not copy the command.'))
        } }, 'Copy command') : null,
        h('button', { type: 'button', class: 'btn ghost small', disabled: this.loading, onClick: () => void this.check() }, 'Check again'),
        account.hasToken ? h('button', { type: 'button', class: 'btn ghost small', onClick: () => void this.removeToken(account) }, 'Remove saved token') : null,
        account.provider === 'github' || account.org ? h('button', { type: 'button', class: 'btn ghost small', onClick: () => void this.token(account) }, 'Use a token instead') : null))
  }

  private projectRow(project: DevopsProject): HTMLElement {
    const visible = !this.settings.hiddenProjectIds.includes(project.id)
    return h('div', { class: 'connected-project-row' },
      h('strong', {}, project.name),
      h('span', { class: 'hint', title: project.host ?? '' }, project.provider ? providerLabel(project.provider) : 'No supported remote'),
      h('label', { class: 'hint connected-project-toggle' },
        h('input', { type: 'checkbox', role: 'switch', 'aria-label': `Show ${project.name} on the Board`, checked: visible,
          onChange: (event: Event) => {
            const checked = (event.target as HTMLInputElement).checked
            this.update(old => ({ ...old, hiddenProjectIds: checked ? old.hiddenProjectIds.filter(id => id !== project.id) : [...old.hiddenProjectIds, project.id] }))
          } }),
        'Show on the Board'))
  }

  private render(): void {
    const signature = JSON.stringify([this.accounts, this.projects, this.loading, this.error, this.checkedAt, this.settings])
    if (signature === this.signature) return
    this.signature = signature
    const select = h('select', { id: 'devops-refresh', class: 'text-input', onChange: (event: Event) => {
      const selected = DEVOPS_REFRESH_MINUTES.find(minutes => minutes === Number((event.target as HTMLSelectElement).value))
      if (selected !== undefined) this.update(old => ({ ...old, refreshMinutes: selected }))
    } }, ...DEVOPS_REFRESH_MINUTES.map(minutes => h('option', { value: String(minutes), selected: minutes === this.settings.refreshMinutes },
      `Every ${minutes} ${minutes === 1 ? 'minute' : 'minutes'}`)))
    this.el.replaceChildren(
      this.loading && !this.accounts.length ? h('p', { class: 'hint', role: 'status' }, 'Checking connections…') : h('div', {}, ...this.accounts.map(account => this.accountRow(account))),
      ...(this.error ? [h('p', { role: 'alert' }, this.error), h('button', { type: 'button', class: 'btn ghost', onClick: () => void this.check() }, 'Check again')] : []),
      h('section', { class: 'connected-projects', 'aria-label': 'Projects' },
        h('h3', {}, 'Projects'), h('p', { class: 'hint' }, 'Dawsha detects the provider from each project’s Git remote.'),
        ...this.projects.map(project => this.projectRow(project)),
        !this.projects.length && !this.loading ? h('p', { class: 'hint' }, 'No projects added yet.') : null),
      h('div', { class: 'set-row' }, h('div', { class: 'set-main' },
        h('label', { class: 'set-name', for: 'devops-refresh' }, 'Refresh'),
        h('p', { class: 'hint' }, 'Background refresh is read-only. Dawsha asks before posting a review, commenting, resolving a thread or rerunning a pipeline.')),
      h('div', { class: 'set-control' }, selectMenu(select))))
  }
}

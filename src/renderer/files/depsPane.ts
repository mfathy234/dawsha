import { api } from '../api'
import type { DepsCheck, DepsOutput } from '../../shared/depsApi'
import { MANAGER_LABEL, countByChange, displayCommand, updateCommands, type BumpKind, type DepsProject, type OutdatedPackage } from '../../shared/depsOutdated'
import { confirmDialog } from '../components/dialogs'
import { selectMenu } from '../components/selectMenu'
import { toast } from '../components/toast'
import { h } from '../dom'
import type { PanelExtra } from './bottomPanel'
import './depsPane.css'

export interface DepsHooks {
  folder(): string | null
}

type Filter = 'all' | BumpKind
const FILTERS: ReadonlyArray<{ id: Filter; label: string }> = [{ id: 'all', label: 'All updates' }, { id: 'major', label: 'Major' }, { id: 'minor', label: 'Minor' }, { id: 'patch', label: 'Patch' }]
const CHANGE_LABEL: Record<BumpKind, string> = { major: 'Major', minor: 'Minor', patch: 'Patch', other: 'Other' }
const ROW_LIMIT = 200
const plural = (count: number, word: string): string => `${count} ${word}${count === 1 ? '' : 's'}`

export const agoText = (at: number, now: number = Date.now()): string => {
  const minutes = Math.floor((now - at) / 60_000)
  return minutes < 1 ? 'just now' : `${minutes} min ago`
}

export function namesOf(names: readonly string[]): string {
  if (names.length <= 2) return names.join(' and ')
  return `${names.slice(0, 2).join(', ')} and ${names.length - 2} more`
}

/** The Dependencies tab: outdated packages of the project, checked only when Check is pressed, updated only after a confirm that names them. */
export class DepsPane implements PanelExtra {
  readonly id = 'deps'
  readonly label = 'Dependencies'
  readonly el = h('div', { class: 'files-deps', id: 'files-deps', role: 'tabpanel', hidden: true })
  private loadedFolder: string | null = null
  private projects: DepsProject[] = []
  private projectId = ''
  private message = ''
  private results = new Map<string, Extract<DepsCheck, { ok: true }>>()
  private error = ''
  private picked = new Set<string>()
  private filter: Filter = 'all'
  private checking = false
  private updating = false
  private showAll = false
  private output = ''
  private outputState: '' | 'running' | 'done' | 'failed' = ''
  private updateId = ''
  private token = 0
  private readonly stopListening: () => void

  constructor(private readonly hooks: DepsHooks) {
    this.stopListening = api.tools.deps.onOutput((event) => this.onOutput(event))
    this.render()
  }

  activate(active: boolean): void {
    if (!active) return
    const folder = this.hooks.folder()
    if (folder !== this.loadedFolder) void this.load()
  }

  private get project(): DepsProject | undefined {
    return this.projects.find((entry) => entry.id === this.projectId)
  }

  private async load(): Promise<void> {
    const folder = this.hooks.folder()
    const token = ++this.token
    this.loadedFolder = folder
    this.results = new Map()
    this.picked = new Set()
    this.error = ''
    this.output = ''
    this.outputState = ''
    if (!folder) {
      this.projects = []
      this.message = 'Open a project to see its dependencies.'
      this.render()
      return
    }
    this.message = 'Looking for package files...'
    this.render()
    const scan = await api.tools.deps.scan(folder)
    if (token !== this.token) return
    this.projects = scan.ok ? scan.projects : []
    this.projectId = this.projects[0]?.id ?? ''
    this.message = scan.ok ? (this.projects.length === 0 ? 'No package.json, .NET project or requirements.txt in this project.' : '') : scan.error
    await this.loadCached()
    if (token === this.token) this.render()
  }

  private async loadCached(): Promise<void> {
    const folder = this.loadedFolder
    if (!folder || !this.projectId || this.results.has(this.projectId)) return
    const cached = await api.tools.deps.cached({ folder, projectId: this.projectId })
    if (cached?.ok) this.results.set(this.projectId, cached)
  }

  private async check(): Promise<void> {
    const folder = this.loadedFolder
    const project = this.project
    if (!folder || !project || this.checking || this.updating) return
    this.checking = true
    this.error = ''
    this.render()
    const result = await api.tools.deps.check({ folder, projectId: project.id })
    this.checking = false
    if (result.ok) {
      this.results.set(project.id, result)
      this.picked = new Set()
    } else if (!result.cancelled) this.error = result.error
    this.render()
  }

  private cancel(): void {
    const folder = this.loadedFolder
    if (folder && this.projectId) void api.tools.deps.cancel({ folder, projectId: this.projectId })
  }

  private packages(): OutdatedPackage[] {
    return this.results.get(this.projectId)?.packages ?? []
  }

  private chosen(): OutdatedPackage[] {
    return this.packages().filter((pkg) => this.picked.has(pkg.name))
  }

  private commandPreview(): string {
    const project = this.project
    const chosen = this.chosen()
    if (!project || chosen.length === 0) return 'Select packages to preview the command.'
    return updateCommands(project.manager, project.file, chosen.map((pkg) => ({ name: pkg.name, version: pkg.latest }))).map(displayCommand).join('\n')
  }

  private async update(targets: OutdatedPackage[]): Promise<void> {
    const folder = this.loadedFolder
    const project = this.project
    if (!folder || !project || targets.length === 0 || this.updating || this.checking) return
    const names = targets.map((pkg) => pkg.name)
    const commands = updateCommands(project.manager, project.file, targets.map((pkg) => ({ name: pkg.name, version: pkg.latest })))
    const majors = targets.filter((pkg) => pkg.change === 'major')
    const warning = majors.length > 0 ? ` Major updates can break your code: ${majors.map((pkg) => `${pkg.name} ${pkg.current ?? 'new'} to ${pkg.latest}`).join(', ')}.` : ''
    const ok = await confirmDialog({
      title: `Update ${plural(targets.length, 'package')}?`,
      body: `This runs ${commands.map(displayCommand).join(' then ')} in ${project.label}, and changes its package files: ${names.join(', ')}.${warning}`,
      confirmLabel: `Update ${namesOf(names)}`,
      danger: false
    })
    if (!ok) return
    this.updating = true
    this.output = ''
    this.outputState = 'running'
    this.render()
    const start = await api.tools.deps.update({ folder, projectId: project.id, packages: targets.map((pkg) => ({ name: pkg.name, version: pkg.latest })) })
    if (!start.ok) {
      this.updating = false
      this.outputState = 'failed'
      this.output = start.error
      this.render()
      return
    }
    this.updateId = start.updateId
  }

  private onOutput(event: DepsOutput): void {
    if (event.updateId !== this.updateId) return
    if (event.text) {
      this.output += event.text
      const pre = this.el.querySelector('#files-deps-output')
      if (pre) {
        pre.textContent = this.output
        pre.scrollTop = pre.scrollHeight
      }
    }
    if (!event.done) return
    this.updating = false
    this.outputState = event.done.ok ? 'done' : 'failed'
    if (!event.done.ok && event.done.error) this.output += `\n${event.done.error}\n`
    if (event.done.ok) {
      this.picked = new Set()
      this.results.delete(this.projectId)
      toast('Packages updated. Press Check to see what is left.', 'info')
    }
    this.render()
  }

  private summary(): string {
    const project = this.project
    if (!project) return ''
    const result = this.results.get(project.id)
    const head = `${project.label} · ${MANAGER_LABEL[project.manager]}`
    if (!result) return `${head} · not checked yet`
    const count = result.packages.length
    const majors = countByChange(result.packages, 'major')
    return `${head} · ${count === 0 ? 'everything is up to date' : plural(count, 'available update')}${majors > 0 ? `, ${majors} major` : ''} · checked ${agoText(result.checkedAt)}`
  }

  private controls(): HTMLElement {
    const filter = h('select', { class: 'files-tool-select', id: 'files-deps-filter', 'aria-label': 'Show', onChange: () => {
      this.filter = filter.value as Filter
      this.showAll = false
      this.render()
    } }, ...FILTERS.map((item) => h('option', { value: item.id }, item.label)))
    filter.value = this.filter
    const projects = this.projects.length > 1
      ? (() => {
          const select = h('select', { class: 'files-tool-select', id: 'files-deps-project', 'aria-label': 'Project', onChange: () => {
            this.projectId = select.value
            this.picked = new Set()
            this.error = ''
            this.showAll = false
            void this.loadCached().then(() => this.render())
          } }, ...this.projects.map((project) => h('option', { value: project.id }, `${project.label} (${MANAGER_LABEL[project.manager]})`)))
          select.value = this.projectId
          return selectMenu(select)
        })()
      : null
    const busy = this.checking
    return h('div', { class: 'files-tool-controls' }, projects, selectMenu(filter),
      busy
        ? h('button', { class: 'btn small', type: 'button', id: 'files-deps-cancel', onClick: () => this.cancel() }, 'Cancel')
        : h('button', { class: 'btn small', type: 'button', id: 'files-deps-check', disabled: this.updating, onClick: () => void this.check() }, 'Check for updates'))
  }

  private row(pkg: OutdatedPackage): HTMLElement {
    const on = this.picked.has(pkg.name)
    const toggle = h('input', { type: 'checkbox', class: 'files-deps-check', 'aria-label': `Select ${pkg.name}`, 'data-pick': pkg.name, onChange: () => {
      if (toggle.checked) this.picked.add(pkg.name)
      else this.picked.delete(pkg.name)
      this.render()
    } })
    toggle.checked = on
    return h('div', { class: `files-deps-row${on ? ' on' : ''}`, role: 'row', 'data-dep': pkg.name },
      toggle,
      h('span', { class: 'files-deps-name', title: pkg.name }, pkg.name),
      h('span', { class: 'files-deps-ver', title: 'Installed' }, pkg.current ?? 'not installed'),
      h('span', { class: 'files-deps-ver', title: 'Wanted' }, pkg.wanted ?? ''),
      h('span', { class: 'files-deps-ver latest', title: 'Latest' }, pkg.latest),
      h('span', { class: `files-deps-change ${pkg.change}` }, pkg.change === 'major' ? 'Major, may break' : CHANGE_LABEL[pkg.change]),
      h('button', { class: 'btn ghost small', type: 'button', 'data-update': pkg.name, disabled: this.updating || this.checking, 'aria-label': `Update ${pkg.name} to ${pkg.latest}`, onClick: () => void this.update([pkg]) }, 'Update'))
  }

  private table(): HTMLElement | null {
    const result = this.results.get(this.projectId)
    if (!result) return null
    const rows = result.packages.filter((pkg) => this.filter === 'all' || pkg.change === this.filter)
    if (rows.length === 0) return h('p', { class: 'files-side-empty', id: 'files-deps-none' }, result.packages.length === 0 ? 'Everything is up to date.' : 'No updates of this kind.')
    const shown = this.showAll ? rows : rows.slice(0, ROW_LIMIT)
    return h('div', { class: 'files-deps-list', role: 'table', 'aria-label': 'Outdated packages' },
      h('div', { class: 'files-deps-row head', role: 'row' }, h('span'), h('span', {}, 'Package'), h('span', {}, 'Installed'), h('span', {}, 'Wanted'), h('span', {}, 'Latest'), h('span', {}, 'Change'), h('span')),
      ...shown.map((pkg) => this.row(pkg)),
      rows.length > shown.length ? h('button', { class: 'btn ghost small', type: 'button', id: 'files-deps-more', onClick: () => { this.showAll = true; this.render() } }, `Show ${rows.length - shown.length} more`) : null)
  }

  private render(): void {
    const chosen = this.chosen()
    const result = this.results.get(this.projectId)
    const table = this.table()
    this.el.replaceChildren(
      h('div', { class: 'files-tool-head' }, h('span', { class: 'files-tool-summary', id: 'files-deps-summary' }, this.checking ? `${this.project?.label ?? ''} · checking...` : this.summary()), this.projects.length > 0 ? this.controls() : null),
      ...(this.message ? [h('p', { class: 'files-side-empty', id: 'files-deps-message' }, this.message)] : []),
      ...(this.error ? [h('p', { class: 'files-tool-problem', id: 'files-deps-error' }, this.error)] : []),
      ...(this.project && !result && !this.checking && !this.error ? [h('p', { class: 'files-side-empty', id: 'files-deps-idle' }, 'Nothing runs until you press Check for updates.')] : []),
      ...(table ? [table] : []),
      ...(result && result.packages.length > 0
        ? [h('div', { class: 'files-deps-command' },
            h('span', { class: 'files-deps-command-label' }, 'Update command'),
            h('code', { class: 'files-deps-command-text', id: 'files-deps-command' }, this.commandPreview()),
            h('button', { class: 'btn small primary', type: 'button', id: 'files-deps-update', disabled: chosen.length === 0 || this.updating || this.checking, onClick: () => void this.update(chosen) }, chosen.length === 0 ? 'Update selected' : `Update ${plural(chosen.length, 'package')}`))]
        : []),
      ...(this.outputState
        ? [h('div', { class: 'files-deps-out' },
            h('span', { class: 'files-deps-out-state', id: 'files-deps-state' }, this.outputState === 'running' ? 'Updating...' : this.outputState === 'done' ? 'Updated' : 'Update failed'),
            h('pre', { class: 'files-deps-output', id: 'files-deps-output' }, this.output))]
        : []))
  }

  dispose(): void {
    this.stopListening()
  }
}

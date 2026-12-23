import { DEVOPS_REOPEN_MS, pipelineLabel, providerLabel, type DevopsSnapshot, type PipelineStatus, type ProjectDelivery } from '../../shared/devops'
import { foldNotices } from '../../shared/boardNotice'
import { openSettings } from '../actions'
import { h } from '../dom'
import { accountText, devops, unwrap } from './client'

export class DeliveryFeed {
  snapshot: DevopsSnapshot | null = null
  loading = false
  error = ''
  private interval: number | undefined
  private minutes = 0
  private key = ''
  private active = false
  private refreshedAt = -Infinity

  constructor(private readonly paint: () => void) {}

  update(active: boolean, minutes: number, key: string, poll = true): void {
    const opened = active && !this.active
    this.active = active
    if (!active) {
      window.clearInterval(this.interval)
      this.interval = undefined
      return
    }
    const changed = key !== this.key
    this.key = key
    if (poll && (this.interval === undefined || this.minutes !== minutes)) {
      window.clearInterval(this.interval)
      this.interval = window.setInterval(() => void this.refresh(false), minutes * 60_000)
      this.minutes = minutes
    }
    if (changed) this.snapshot = null
    if (changed || (opened && (!this.snapshot || Date.now() - this.refreshedAt >= DEVOPS_REOPEN_MS))) void this.refresh('open')
  }

  async refresh(force: boolean | 'open' = true): Promise<void> {
    if (this.loading) return
    this.loading = true
    const key = this.key
    this.error = ''
    this.paint()
    try {
      const snapshot = await unwrap(devops().snapshot(force))
      if (key === this.key) {
        this.snapshot = snapshot
        this.refreshedAt = Date.now()
      }
    } catch (error) {
      this.error = (error as Error).message
    } finally {
      this.loading = false
      this.paint()
      if (key !== this.key && this.active) void this.refresh('open')
    }
  }
}

export function deliveryButton(label: string, run: () => void, primary = false): HTMLButtonElement {
  return h('button', { type: 'button', class: `btn ${primary ? 'primary' : 'ghost'} small`, onClick: run }, label)
}

export function pipelineText(status: PipelineStatus, label = pipelineLabel[status]): HTMLElement {
  return h('span', { class: `delivery-status delivery-${status}` }, label)
}

/** With `fold`, the permission notices become one amber sentence and the button says what to do about it. */
export function deliveryNotice(feed: DeliveryFeed, projects: readonly ProjectDelivery[], fold = false): HTMLElement | null {
  const selected = projects.filter(project => project.provider)
  const disabled = feed.snapshot?.accounts.filter(account => account.state !== 'connected'
    && selected.some(project => project.provider === account.provider && project.host === account.host
      && project.org?.toLowerCase() === account.org?.toLowerCase())) ?? []
  const problems = disabled.map(account => `${providerLabel(account.provider)}: ${accountText(account)}`)
  if (fold && !(feed.loading && !feed.snapshot)) return foldedNotice(feed, selected, problems)
  const message = feed.loading && !feed.snapshot ? 'Loading pull requests…'
    : [feed.error, ...problems, ...selected.flatMap(project => (project.notices ?? []).map(notice => `${project.name}: ${notice}`)),
      selected.some(project => project.unavailable && !project.notices?.length) ? 'Some projects could not be read.' : ''].filter(Boolean).join(' ')
  return message ? h('div', { class: 'delivery-notice', role: 'status' },
    h('p', {}, message), deliveryButton('Connected accounts', () => openSettings('connected-accounts'))) : null
}

function foldedNotice(feed: DeliveryFeed, selected: readonly ProjectDelivery[], problems: readonly string[]): HTMLElement | null {
  const folded = foldNotices(selected.map(project => ({ name: project.name, notices: project.notices ?? [] })))
  const generic = selected.some(project => project.unavailable && !project.notices?.length) ? 'Some projects could not be read.' : ''
  const rest = [feed.error, ...problems, ...folded.others, generic].filter(Boolean).join(' ')
  if (!folded.lead && !rest) return null
  return h('div', { class: 'delivery-notice wb-notice', role: 'status' },
    h('p', {}, folded.lead ? h('strong', {}, folded.lead) : null, folded.lead ? ` ${folded.detail}${rest ? ' ' : ''}` : null, rest || null),
    deliveryButton('Fix in Connected accounts', () => openSettings('connected-accounts')))
}

import { pipelineLabel, providerLabel, type DevopsSnapshot, type PipelineStatus, type ProjectDelivery } from '../../shared/devops'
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

  constructor(private readonly paint: () => void) {}

  update(active: boolean, minutes: number, key: string, refreshOnOpen: boolean): void {
    if (!active) {
      window.clearInterval(this.interval)
      this.interval = undefined
      return
    }
    const opened = this.interval === undefined
    const changed = key !== this.key
    this.key = key
    if (opened || this.minutes !== minutes) {
      window.clearInterval(this.interval)
      this.interval = window.setInterval(() => void this.refresh(false), minutes * 60_000)
      this.minutes = minutes
    }
    if (changed) this.snapshot = null
    if (opened || changed) void this.refresh(changed || refreshOnOpen)
  }

  async refresh(force = true): Promise<void> {
    if (this.loading) return
    this.loading = true
    this.error = ''
    this.paint()
    try {
      this.snapshot = await unwrap(devops().snapshot(force))
    } catch (error) {
      this.error = (error as Error).message
    } finally {
      this.loading = false
      this.paint()
    }
  }
}

export function deliveryButton(label: string, run: () => void, primary = false): HTMLButtonElement {
  return h('button', { type: 'button', class: `btn ${primary ? 'primary' : 'ghost'} small`, onClick: run }, label)
}

export function pipelineText(status: PipelineStatus, label = pipelineLabel[status]): HTMLElement {
  return h('span', { class: `delivery-status delivery-${status}` }, label)
}

export function deliveryNotice(feed: DeliveryFeed, projects: readonly ProjectDelivery[]): HTMLElement | null {
  const selected = projects.filter(project => project.provider)
  const disabled = feed.snapshot?.accounts.filter(account => account.state !== 'connected'
    && selected.some(project => project.provider === account.provider && project.host === account.host)) ?? []
  const problems = disabled.map(account => `${providerLabel(account.provider)}: ${accountText(account)}`)
  const message = feed.loading && !feed.snapshot ? 'Loading pull requests, sprint items and environments…'
    : feed.error || problems.join(' ') || (selected.some(project => project.unavailable) ? 'Some projects could not be read.' : '')
  return message ? h('div', { class: 'delivery-notice', role: 'status' },
    h('p', {}, message), deliveryButton('Connected accounts', () => openSettings('connected-accounts'))) : null
}

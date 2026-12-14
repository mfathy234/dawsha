import type { DevPortsResult } from '../../shared/devPorts'
import { api } from '../api'

const EVERY_MS = 5000

/**
 * The one reader of listening ports for every view that shows them. It asks the main process only while some view holds it
 * (a visible Home widget or In this chat card), never overlaps two reads, and pauses while the window is hidden.
 */
class DevPortsStore {
  result: DevPortsResult | null = null
  loading = false
  private users = 0
  private timer: number | undefined
  private readonly listeners = new Set<() => void>()

  listen(paint: () => void): () => void {
    this.listeners.add(paint)
    return () => this.listeners.delete(paint)
  }

  hold(on: boolean): void {
    const before = this.users
    this.users = Math.max(0, this.users + (on ? 1 : -1))
    if (before === 0 && this.users > 0) {
      void this.refresh()
      this.timer = window.setInterval(() => { if (!document.hidden) void this.refresh() }, EVERY_MS)
    } else if (before > 0 && this.users === 0) {
      window.clearInterval(this.timer)
    }
  }

  async refresh(): Promise<void> {
    if (this.loading) return
    this.loading = true
    try {
      this.result = await api.listDevPorts()
    } catch {
      this.result = { ok: false, error: 'Could not read the open ports.' }
    } finally {
      this.loading = false
      for (const paint of this.listeners) paint()
    }
  }
}

export const devPortsStore = new DevPortsStore()

/** A small least-recently-used map: reading a key makes it the newest; the oldest go when the cap is passed. */
export class LruCache<V> {
  private readonly map = new Map<string, V>()

  constructor(private readonly max: number) {}

  get size(): number {
    return this.map.size
  }

  clear(): void {
    this.map.clear()
  }

  get(key: string): V | undefined {
    const value = this.map.get(key)
    if (value === undefined) return undefined
    this.map.delete(key)
    this.map.set(key, value)
    return value
  }

  set(key: string, value: V): void {
    this.map.delete(key)
    this.map.set(key, value)
    while (this.map.size > this.max) {
      const oldest = this.map.keys().next().value
      if (oldest === undefined) break
      this.map.delete(oldest)
    }
  }
}

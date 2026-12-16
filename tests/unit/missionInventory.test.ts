import { expect, it } from 'vitest'
import { readInventory } from '../../src/main/missions/inventory'

it('reads a pinned commit only from an explicitly configured root', async () => {
  const projects = [{id:'here',folder:process.cwd()}]
  await expect(readInventory(projects,'../')).rejects.toThrow()
  const snapshot = await readInventory(projects,'here')
  expect(snapshot.head).toMatch(/^[0-9a-f]{40}$/)
  expect(snapshot.files).toContain('src/shared/missions.ts')
  expect(snapshot.files).not.toContain('node_modules/vitest.local.mjs')
})

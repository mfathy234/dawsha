import { afterAll, describe, expect, it } from 'vitest'
import { access, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createToolchain } from '../../src/main/toolchain'
import type { ToolchainId } from '../../src/shared/debug'

const real = process.env.DAWSHA_REAL_TOOLCHAIN === '1'
const dir = join(tmpdir(), `dawsha-real-tc-${process.pid}`)
afterAll(async () => { await rm(dir, { recursive: true, force: true }) })

describe.skipIf(!real)('real pinned downloads (DAWSHA_REAL_TOOLCHAIN=1)', () => {
  for (const id of ['sharpdbg', 'netcoredbg', 'js-debug', 'debugpy'] as ToolchainId[]) {
    it(`downloads, verifies and unpacks ${id}`, async () => {
      const toolchain = createToolchain({ dir, emit: () => undefined })
      const status = await toolchain.status(id)
      if (!status.platformSupported) return
      await toolchain.install(id)
      const place = await toolchain.location(id)
      expect(place).not.toBeNull()
      await access(place!.entry)
    }, 120_000)
  }
})

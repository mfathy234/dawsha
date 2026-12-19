import { defineConfig } from 'vitest/config'
import base from '../../../vitest.config'

// Re-records tests/fixtures/replay from @xterm/headless. Not part of the unit run.
export default defineConfig({ ...base, test: { ...base.test, include: ['tests/perf/replay/record.test.ts', 'tests/perf/replay/bidi.record.test.ts'], globalSetup: [] } })

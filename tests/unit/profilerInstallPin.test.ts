import { describe, expect, it } from 'vitest'
import { PROFILER_TOOL_VERSION, installArgs } from '../../src/main/profiler/backend'

describe('profiler tool installs', () => {
  it('name an exact version for every tool', () => {
    for (const tool of ['dotnet-trace', 'dotnet-counters', 'dotnet-gcdump']) {
      expect(installArgs(tool)).toEqual(['tool', 'install', '-g', tool, '--version', PROFILER_TOOL_VERSION])
    }
    expect(PROFILER_TOOL_VERSION).toMatch(/^\d+\.\d+\.\d+$/)
  })
})

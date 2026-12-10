import { describe, expect, it } from 'vitest'
import { validateHttpCall } from '../../src/main/http/validation'
import { HTTP_BODY_CAP_MAX_BYTES, HTTP_HISTORY_LIMIT_MAX } from '../../src/shared/http/types'

describe('HTTP settings bounds', () => {
  const settings = { agentAccess: 'ask-writes', trustedWriteEnvironments: [], historyLimit: 500, bodyCapBytes: 10 * 1024 * 1024 }

  it('accepts the limits and rejects values above them', () => {
    expect(() => validateHttpCall('saveSettings', [settings])).not.toThrow()
    expect(() => validateHttpCall('saveSettings', [{ ...settings, historyLimit: HTTP_HISTORY_LIMIT_MAX }])).not.toThrow()
    expect(() => validateHttpCall('saveSettings', [{ ...settings, historyLimit: HTTP_HISTORY_LIMIT_MAX + 1 }])).toThrow('Invalid')
    expect(() => validateHttpCall('saveSettings', [{ ...settings, bodyCapBytes: HTTP_BODY_CAP_MAX_BYTES }])).not.toThrow()
    expect(() => validateHttpCall('saveSettings', [{ ...settings, bodyCapBytes: HTTP_BODY_CAP_MAX_BYTES + 1 }])).toThrow('Invalid')
  })
})

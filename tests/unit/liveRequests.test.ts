import { expect, it, vi } from 'vitest'
import { requestLine, isDotNetCommand } from '../../src/main/liveRequests'
vi.mock('electron', () => ({ app: {} }))

it('limits request rows to the selected port and drops queries', () => {
  const line = JSON.stringify({ time:'12:00:00.123', request:'GET /AdminAuth/MyPolicies?value=private', status:'401', port:'2007' })
  expect(requestLine(line, 2007)).toBe('12:00:00.123 WARN GET /AdminAuth/MyPolicies  401')
  expect(requestLine(line, 2008)).toBeNull()
  expect(requestLine('bad', 2007)).toBeNull()
})

it('recognizes .NET development hosts', () => {
  expect(isDotNetCommand('"/project/bin/Debug/net10.0/App.exe"')).toBe(true)
  expect(isDotNetCommand('dotnet App.dll')).toBe(true)
  expect(isDotNetCommand('/usr/bin/dotnet App.dll')).toBe(true)
  expect(isDotNetCommand('node.exe app.js')).toBe(false)
})

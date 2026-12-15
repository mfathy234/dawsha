import type { HttpApi } from './api'

/** One channel per contract method, matching the other feature preload adapters. */
export const HTTP_IPC = {
  load: 'http:load', saveCollection: 'http:save-collection', deleteCollection: 'http:delete-collection',
  saveFolder: 'http:save-folder', deleteFolder: 'http:delete-folder', saveRequest: 'http:save-request', deleteRequest: 'http:delete-request', move: 'http:move',
  saveEnvironment: 'http:save-environment', deleteEnvironment: 'http:delete-environment', saveGlobals: 'http:save-globals', setActiveEnvironment: 'http:set-active-environment', revealSecret: 'http:reveal-secret',
  send: 'http:send', cancel: 'http:cancel', history: 'http:history', historyResponse: 'http:history-response', clearHistory: 'http:clear-history', cookies: 'http:cookies', clearCookies: 'http:clear-cookies', fetchOAuthToken: 'http:fetch-oauth-token',
  parseCurl: 'http:parse-curl', snippet: 'http:snippet', importFrom: 'http:import', exportCollection: 'http:export', pickFile: 'http:pick-file', saveFile: 'http:save-file', loadTabs: 'http:load-tabs', saveTabs: 'http:save-tabs',
  startRun: 'http:start-run', stopRun: 'http:stop-run', listRuns: 'http:list-runs', getRun: 'http:get-run', describeVariables: 'http:describe-variables', onRunProgress: 'http:run-progress',
  mocks: 'http:mocks', saveMock: 'http:save-mock', startMock: 'http:start-mock', stopMock: 'http:stop-mock', deleteMock: 'http:delete-mock', mockLog: 'http:mock-log', onMockHit: 'http:mock-hit',
  wsConnect: 'http:ws-connect', wsSend: 'http:ws-send', wsClose: 'http:ws-close', onWsEvent: 'http:ws-event',
  approvals: 'http:approvals', answerApproval: 'http:answer-approval', onApproval: 'http:approval', onHistory: 'http:history-event', onWorkspaceChanged: 'http:workspace-changed',
  settings: 'http:settings', saveSettings: 'http:save-settings'
} as const satisfies Record<keyof HttpApi, string>

export const HTTP_EVENTS = ['onRunProgress', 'onMockHit', 'onWsEvent', 'onApproval', 'onHistory', 'onWorkspaceChanged'] as const

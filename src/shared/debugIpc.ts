import type {
  CustomConfigInput,
  DebugControl,
  DebugEvent,
  EvalResult,
  RunApp,
  RunConfigList,
  RunMode,
  RunOptions,
  RunOutcome,
  SavedBreakpoints,
  SourceBreakpoint,
  StackPage,
  ScopeInfo,
  ToolchainId,
  ToolchainStatus,
  VariablePage
} from './debug'

export const DEBUG_IPC = {
  configs: 'debug:configs',
  saveConfig: 'debug:save-config',
  removeConfig: 'debug:remove-config',
  selectConfig: 'debug:select-config',
  run: 'debug:run',
  stop: 'debug:stop',
  stopAll: 'debug:stop-all',
  restart: 'debug:restart',
  apps: 'debug:apps',
  output: 'debug:output',
  stopPortOwner: 'debug:stop-port-owner',
  trustConfig: 'debug:trust-config',
  fileSaved: 'debug:file-saved',
  toolchains: 'debug:toolchains',
  installToolchain: 'debug:install-toolchain',
  cancelInstall: 'debug:cancel-install',
  breakpoints: 'debug:breakpoints',
  setBreakpoints: 'debug:set-breakpoints',
  setExceptions: 'debug:set-exceptions',
  control: 'debug:control',
  stack: 'debug:stack',
  scopes: 'debug:scopes',
  variables: 'debug:variables',
  evaluate: 'debug:evaluate',
  event: 'debug:event'
} as const satisfies Record<string, `debug:${string}`>

export interface DebugApi {
  configs(folder: string): Promise<RunConfigList>
  saveConfig(folder: string, input: CustomConfigInput): Promise<RunConfigList>
  removeConfig(folder: string, id: string): Promise<RunConfigList>
  selectConfig(folder: string, id: string): Promise<void>
  run(folder: string, configId: string, mode: RunMode, options?: RunOptions): Promise<RunOutcome>
  stop(appId: string): Promise<void>
  stopAll(folder: string): Promise<void>
  restart(appId: string): Promise<RunOutcome>
  apps(): Promise<RunApp[]>
  /** The retained output of an app, for a tab opened after it started. */
  output(appId: string): Promise<{ text: string; seq: number }>
  /** Stops the process that holds a port. Main checks the pid still owns it before killing the tree. */
  stopPortOwner(pid: number, port: number): Promise<boolean>
  /** Approves the committed configuration as it is now. True when main stored the approval because the hash still matches the file. */
  trustConfig(folder: string, configId: string, hash: string): Promise<boolean>
  /** Tells main a file of the checkout was saved: a debug session then shows Restart to apply. */
  fileSaved(folder: string, path: string): Promise<void>
  toolchains(): Promise<ToolchainStatus[]>
  installToolchain(id: ToolchainId): Promise<ToolchainStatus>
  cancelInstall(id: ToolchainId): Promise<void>
  breakpoints(folder: string): Promise<SavedBreakpoints>
  setBreakpoints(folder: string, file: string, items: SourceBreakpoint[]): Promise<void>
  setExceptions(folder: string, enabledIds: string[]): Promise<void>
  control(sessionId: string, control: DebugControl): Promise<void>
  stack(sessionId: string, start: number): Promise<StackPage>
  scopes(sessionId: string, frameId: number): Promise<ScopeInfo[]>
  variables(sessionId: string, ref: number, start: number): Promise<VariablePage>
  evaluate(sessionId: string, frameId: number | null, expression: string, context: 'watch' | 'repl' | 'hover'): Promise<EvalResult>
  onEvent(listener: (event: DebugEvent) => void): () => void
}

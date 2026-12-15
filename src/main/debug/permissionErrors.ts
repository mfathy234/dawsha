const DENIED = /\bEPERM\b|operation not permitted|not permitted|task_for_pid|developer tools|entitlement|code signature|taskgated|ptrace|permission denied|cannot attach|could not attach|failed to attach/i

/** Turns a debugger permission failure into what to allow; any other message is returned as it is. */
export function explainDebugError(message: string, platform: NodeJS.Platform = process.platform): string {
  if (!DENIED.test(message)) return message
  if (platform === 'darwin') {
    return 'macOS did not let Dawsha attach the debugger. Open System Settings, Privacy & Security, Developer Tools, switch on Dawsha, then restart Dawsha and try again. If macOS blocked the downloaded debugger, install it again from the Run & Debug view.'
  }
  if (platform === 'linux') {
    return 'Linux did not let the debugger attach to the program. Allow it by running "sudo sysctl -w kernel.yama.ptrace_scope=0" (or start the program from Dawsha, not another terminal), then try again.'
  }
  return 'Windows did not let the debugger attach to the program. Run the program as the same user as Dawsha, close any other debugger attached to it, then try again.'
}

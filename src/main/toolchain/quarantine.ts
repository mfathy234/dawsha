import { execFile } from 'node:child_process'

export type XattrExec = (file: string, args: string[]) => Promise<void>

const run: XattrExec = (file, args) => new Promise((resolve) => { execFile(file, args, { timeout: 30_000, windowsHide: true }, () => resolve()) })

/** macOS marks downloaded files as quarantined and refuses to run them unsigned; the checksum has passed, so the mark is removed. Other systems do nothing. */
export async function clearQuarantine(dir: string, platform: NodeJS.Platform = process.platform, exec: XattrExec = run): Promise<void> {
  if (platform !== 'darwin') return
  await exec('/usr/bin/xattr', ['-dr', 'com.apple.quarantine', dir])
}

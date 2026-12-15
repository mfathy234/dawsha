import type { ProjectFileResult, ProjectFileWriteResult } from './gitStatus'

export const WORKBENCH_IPC = {
  readFile: 'workbench:readFile',
  readHead: 'workbench:readHead',
  writeFile: 'workbench:writeFile'
} as const satisfies Record<string, `workbench:${string}`>

export interface WorkbenchApi {
  /** A project file decoded in the chosen encoding (UTF-8 when none is given). */
  readFile(folder: string, path: string, encoding?: string): Promise<ProjectFileResult>
  /** The first part of a file too big to open whole, read-only. */
  readHead(folder: string, path: string, encoding?: string): Promise<ProjectFileResult>
  /** Saves text in the chosen encoding, refusing when the file changed on disk since `expectedMtime`. */
  writeFile(folder: string, path: string, text: string, expectedMtime: number, encoding?: string, sourceEncoding?: string): Promise<ProjectFileWriteResult>
}

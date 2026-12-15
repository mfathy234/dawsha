const RESERVED = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/i
const FORBIDDEN = /[<>:"/\\|?*\u0000-\u001f]/
const MAX_NAME = 255

/** Why a file or folder name cannot be used, or null when it is fine. `siblings` are the names already in the folder. */
export function entryNameError(name: string, siblings: readonly string[] = [], current?: string): string | null {
  if (name === '') return 'Enter a name.'
  if (name === '.' || name === '..') return 'That name is not allowed.'
  if (FORBIDDEN.test(name)) return 'A name cannot contain / \\ : * ? " < > | or control characters.'
  if (name.length > MAX_NAME) return 'That name is too long.'
  if (/[. ]$/.test(name)) return 'A name cannot end with a dot or a space.'
  if (/^\s/.test(name)) return 'A name cannot start with a space.'
  if (name.toLowerCase() === '.git') return 'That name is reserved.'
  if (RESERVED.test(name.split('.')[0])) return `${name.split('.')[0]} is a reserved name on Windows.`
  const lower = name.toLowerCase()
  if (siblings.some((sibling) => sibling.toLowerCase() === lower && sibling !== current)) return `${name} already exists here.`
  return null
}

export const parentOf = (path: string): string => (path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '')
export const nameOf = (path: string): string => path.slice(path.lastIndexOf('/') + 1)
export const joinPath = (folder: string, name: string): string => (folder === '' ? name : `${folder}/${name}`)

/** Whether `path` is `folder` or lies inside it. */
export const isInside = (folder: string, path: string): boolean => path === folder || path.startsWith(`${folder}/`)

export interface MoveRequest {
  from: string
  to: string
}

/** Why moving `from` to `to` is refused before asking the disk, or null. Paths are project relative. */
export function moveError(move: MoveRequest, kindOfFrom: 'file' | 'folder'): string | null {
  if (move.from === move.to) return 'It is already there.'
  if (kindOfFrom === 'folder' && isInside(move.from, move.to)) return 'A folder cannot be moved into itself.'
  return entryNameError(nameOf(move.to))
}

const windowsStyle = (value: string): boolean => /^[a-zA-Z]:[\\/]/.test(value) || value.startsWith('\\\\')

const slash = (value: string): string => value.replace(/\\/g, '/')

/** An absolute adapter path as a path relative to the checkout (forward slashes), or the path unchanged when it is outside. */
export function toRepoPath(root: string, absolute: string): string {
  const win = windowsStyle(root)
  const base = slash(root).replace(/\/+$/, '')
  const target = slash(absolute)
  const same = (a: string, b: string): boolean => (win ? a.toLowerCase() === b.toLowerCase() : a === b)
  if (target.length > base.length && same(target.slice(0, base.length), base) && target[base.length] === '/') return target.slice(base.length + 1)
  return absolute
}

export function isInside(root: string, absolute: string): boolean {
  return toRepoPath(root, absolute) !== absolute
}

/** A repo-relative path as the absolute path the adapter expects, in the checkout's own separator style. */
export function toAbsolutePath(root: string, repo: string): string {
  if (windowsStyle(repo) || repo.startsWith('/')) return repo
  const win = windowsStyle(root)
  const base = root.replace(/[\\/]+$/, '')
  const joined = `${slash(base)}/${slash(repo)}`
  return win ? joined.replace(/\//g, '\\') : joined
}

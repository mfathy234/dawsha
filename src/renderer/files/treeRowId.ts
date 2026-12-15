/** A DOM id for a tree row. Every character outside letters, digits and "-" becomes `_<hex>_`, so two different paths never share an id. */
export function treeRowId(path: string): string {
  return `files-row-${path.replace(/[^A-Za-z0-9-]/gu, (char) => `_${char.codePointAt(0)!.toString(16)}_`)}`
}

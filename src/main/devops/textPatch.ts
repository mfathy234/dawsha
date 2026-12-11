import { diff } from '@codemirror/merge'

/** Azure provides the two blobs, so construct numbered hunks without writing them to disk. */
export function textPatch(before: string, after: string): string {
  if (before === after) return ''
  const lines = (text: string): string[] => text ? text.replace(/\r\n/g, '\n').replace(/\n$/, '').split('\n') : []
  const left = lines(before)
  const right = lines(after)
  const ids = new Map<string, string>()
  const encode = (line: string): string => {
    let id = ids.get(line)
    if (id === undefined) {
      id = String.fromCharCode(ids.size + 1)
      ids.set(line, id)
    }
    return id
  }
  if (left.length + right.length > 50_000) return ''
  const changes = diff(left.map(encode).join(''), right.map(encode).join(''), { scanLimit: 1000, timeout: 200 })
  const groups: (typeof changes[number])[][] = []
  for (const change of changes) {
    const group = groups.at(-1)
    if (group && change.fromA - group[group.length - 1].toA <= 6) group.push(change)
    else groups.push([change])
  }
  return groups.map(group => {
    const first = group[0]
    const last = group[group.length - 1]
    const prefix = Math.min(3, first.fromA, first.fromB)
    const suffix = Math.min(3, left.length - last.toA, right.length - last.toB)
    const startA = first.fromA - prefix
    const startB = first.fromB - prefix
    const countA = last.toA + suffix - startA
    const countB = last.toB + suffix - startB
    const rows = [`@@ -${startA + Number(countA > 0)},${countA} +${startB + Number(countB > 0)},${countB} @@`]
    let cursor = startA
    for (const change of group) {
      rows.push(...left.slice(cursor, change.fromA).map(line => ` ${line}`))
      rows.push(...left.slice(change.fromA, change.toA).map(line => `-${line}`))
      rows.push(...right.slice(change.fromB, change.toB).map(line => `+${line}`))
      cursor = change.toA
    }
    rows.push(...left.slice(cursor, cursor + suffix).map(line => ` ${line}`))
    return rows.join('\n')
  }).join('\n')
}

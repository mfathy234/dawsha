/** `dotnet-gcdump report` output and the difference between two of them. */

export interface HeapType {
  name: string
  bytes: number
  count: number
}

export interface HeapReport {
  totalBytes: number
  totalObjects: number
  types: HeapType[]
}

const number = (text: string): number => Number(text.replace(/[,\s]/g, ''))

export function parseGcdumpReport(text: string): HeapReport {
  let totalBytes = 0
  let totalObjects = 0
  const types: HeapType[] = []
  let inTable = false
  for (const line of text.split(/\r?\n/)) {
    const bytesLine = /^\s*([\d,]+)\s+GC Heap bytes/i.exec(line)
    if (bytesLine) { totalBytes = number(bytesLine[1]); continue }
    const objectsLine = /^\s*([\d,]+)\s+GC Heap objects/i.exec(line)
    if (objectsLine) { totalObjects = number(objectsLine[1]); continue }
    if (/Object Bytes\s+Count\s+Type/i.test(line)) { inTable = true; continue }
    if (!inTable) continue
    const row = /^\s*([\d,]+)\s+([\d,]+)\s+(\S.*?)\s*$/.exec(line)
    if (row) types.push({ bytes: number(row[1]), count: number(row[2]), name: row[3] })
  }
  return { totalBytes, totalObjects, types }
}

export interface HeapDiffRow {
  name: string
  countBefore: number
  countAfter: number
  countDelta: number
  bytesBefore: number
  bytesAfter: number
  bytesDelta: number
}

export interface HeapDiff {
  bytesDelta: number
  objectsAdded: number
  rows: HeapDiffRow[]
}

export const MAX_DIFF_ROWS = 500

export function diffHeaps(before: HeapReport, after: HeapReport): HeapDiff {
  const rows = new Map<string, HeapDiffRow>()
  for (const type of before.types) rows.set(type.name, { name: type.name, countBefore: type.count, countAfter: 0, countDelta: 0, bytesBefore: type.bytes, bytesAfter: 0, bytesDelta: 0 })
  for (const type of after.types) {
    const row = rows.get(type.name) ?? { name: type.name, countBefore: 0, countAfter: 0, countDelta: 0, bytesBefore: 0, bytesAfter: 0, bytesDelta: 0 }
    row.countAfter = type.count
    row.bytesAfter = type.bytes
    rows.set(type.name, row)
  }
  const list = [...rows.values()].map((row) => ({ ...row, countDelta: row.countAfter - row.countBefore, bytesDelta: row.bytesAfter - row.bytesBefore }))
    .filter((row) => row.countDelta !== 0 || row.bytesDelta !== 0)
    .sort((a, b) => Math.abs(b.bytesDelta) - Math.abs(a.bytesDelta) || Math.abs(b.countDelta) - Math.abs(a.countDelta))
  return {
    bytesDelta: after.totalBytes - before.totalBytes,
    objectsAdded: list.reduce((sum, row) => sum + Math.max(0, row.countDelta), 0),
    rows: list.slice(0, MAX_DIFF_ROWS)
  }
}

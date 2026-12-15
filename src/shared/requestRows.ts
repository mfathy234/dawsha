export interface RequestRow { time: string; method: string; path: string; status: number }

export const STATUS_FILTERS = ['All statuses', '2xx success', '4xx client errors', '5xx server errors'] as const

const LINE = /^(\d{2}:\d{2}:\d{2})\.\d{3} (?:INFO|WARN|ERROR) ([A-Z-]+) (\/\S*)\s+([1-5]\d\d)$/

/** The live HTTP feed's lines as rows, newest first, capped so a busy service never grows the table. */
export function parseRequestRows(output: string, limit = 100): RequestRow[] {
  const rows: RequestRow[] = []
  for (const line of output.split('\n')) {
    const match = LINE.exec(line.trim())
    if (match) rows.push({ time: match[1], method: match[2], path: match[3], status: Number(match[4]) })
  }
  return rows.reverse().slice(0, limit)
}

/** 0 keeps every row; 1, 2 and 3 keep the 2xx, 4xx and 5xx rows of the filter menu. */
export function filterByStatus(rows: readonly RequestRow[], filter: number): RequestRow[] {
  const family = [0, 2, 4, 5][filter] ?? 0
  return family ? rows.filter((row) => Math.floor(row.status / 100) === family) : [...rows]
}

const PORT_KINDS: Record<number, string> = { 1433: 'SQL Server', 5432: 'PostgreSQL', 3306: 'MySQL', 27017: 'MongoDB', 6379: 'Redis' }
export const DB_PORTS = new Set([1433, 5432, 3306, 27017])

export function isDotNet(command: string): boolean {
  return /[\\/]bin[\\/](?:Debug|Release)[\\/]net\d+\.\d+/i.test(command) || /^(?:"[^"]*[\\/]|[^\s"]*[\\/])?dotnet(?:\.exe)?"?\s+/i.test(command)
}

/** A short technology label for a local service, from its command and port. */
export function serviceKind(command: string, port: number | null, fallback: string): string {
  if (port && PORT_KINDS[port]) return PORT_KINDS[port]
  if (isDotNet(command)) return 'ASP.NET Core'
  if (/(?:^|[\\/"\s])node(?:\.exe)?"?(?:\s|$)/i.test(command)) return 'Node.js'
  return fallback
}

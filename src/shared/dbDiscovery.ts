import { DEFAULT_PORTS, ENGINE_LABELS, type DbCandidate, type DbEngine } from './dbConnections'

/** The default ports a local scan probes, in the order the dialog lists what it finds. */
export const DISCOVERY_PORTS: { engine: Exclude<DbEngine, 'sqlite'>; port: number }[] = [
  { engine: 'sqlserver', port: DEFAULT_PORTS.sqlserver },
  { engine: 'postgres', port: DEFAULT_PORTS.postgres },
  { engine: 'mysql', port: DEFAULT_PORTS.mysql },
  { engine: 'mongodb', port: DEFAULT_PORTS.mongodb }
]

const IMAGES: [RegExp, Exclude<DbEngine, 'sqlite'>, number][] = [
  [/(?:^|\/)(?:postgres|postgis|timescale|pgvector|supabase\/postgres|bitnami\/postgresql)/i, 'postgres', 5432],
  [/(?:^|\/)(?:mysql|mariadb|percona)/i, 'mysql', 3306],
  [/mssql|sql-?server|azure-sql-edge/i, 'sqlserver', 1433],
  [/(?:^|\/)(?:mongo|bitnami\/mongodb)/i, 'mongodb', 27017]
]

export interface DockerRow { name: string; image: string; ports: string }

/** Running containers (the rows the Containers tab already reads) that publish a database port on this computer. */
export function parseDockerDatabases(containers: readonly DockerRow[]): DbCandidate[] {
  const found: DbCandidate[] = []
  for (const { name, image, ports } of containers) {
    if (!name || !image) continue
    const kind = IMAGES.find(([pattern]) => pattern.test(image))
    if (!kind) continue
    for (const mapping of ports.split(',')) {
      const match = /(?:^|\s)(?:[\d.]+|\[::\]|:::?)?:?(\d{1,5})->(\d{1,5})\/tcp/.exec(mapping.trim())
      if (!match || Number(match[2]) !== kind[2]) continue
      const port = Number(match[1])
      if (port >= 1 && port <= 65535 && !found.some((c) => c.port === port)) {
        found.push({ engine: kind[1], host: 'localhost', port, name, source: 'docker' })
      }
    }
  }
  return found
}

/** Joins the default-port probe with Docker containers; a container's name beats the generic one, and each port shows once. */
export function mergeCandidates(open: readonly number[], docker: readonly DbCandidate[]): DbCandidate[] {
  const list: DbCandidate[] = [...docker]
  for (const { engine, port } of DISCOVERY_PORTS) {
    if (open.includes(port) && !list.some((c) => c.port === port)) {
      list.push({ engine, host: 'localhost', port, name: ENGINE_LABELS[engine], source: 'local' })
    }
  }
  const rank = (c: DbCandidate) => DISCOVERY_PORTS.findIndex((p) => p.engine === c.engine)
  return list.sort((a, b) => rank(a) - rank(b) || a.port - b.port)
}

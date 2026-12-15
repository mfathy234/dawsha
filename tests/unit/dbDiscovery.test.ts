import { describe, expect, it } from 'vitest'
import { mergeCandidates, parseDockerDatabases } from '../../src/shared/dbDiscovery'

describe('parseDockerDatabases', () => {
  const out = [
    'shop-db\tpostgres:16\t0.0.0.0:5433->5432/tcp, :::5433->5432/tcp',
    'cache\tredis:7\t0.0.0.0:6379->6379/tcp',
    'legacy\tmysql:8\t3306/tcp, 33060/tcp',
    'events\tmongo:7\t127.0.0.1:27018->27017/tcp',
    'sql\tmcr.microsoft.com/mssql/server:2022-latest\t0.0.0.0:14330->1433/tcp',
    'maria\tmariadb:11\t0.0.0.0:3307->3306/tcp',
    ''
  ].join('\n')

  it('keeps database containers with a published port and reports the host port', () => {
    expect(parseDockerDatabases(out).map((c) => [c.engine, c.port, c.name])).toEqual([
      ['postgres', 5433, 'shop-db'], ['mongodb', 27018, 'events'], ['sqlserver', 14330, 'sql'], ['mysql', 3307, 'maria']
    ])
  })

  it('ignores an unpublished port and unrelated images', () => {
    expect(parseDockerDatabases('x\tnginx\t0.0.0.0:80->80/tcp\ny\tmysql:8\t3306/tcp')).toEqual([])
  })
})

describe('mergeCandidates', () => {
  it('lists open default ports once, preferring a container name, in the mockup order', () => {
    const docker = parseDockerDatabases('shop-db\tpostgres:16\t0.0.0.0:5432->5432/tcp')
    const merged = mergeCandidates([27017, 5432, 1433], docker)
    expect(merged.map((c) => [c.engine, c.port, c.name, c.source])).toEqual([
      ['sqlserver', 1433, 'SQL Server', 'local'], ['postgres', 5432, 'shop-db', 'docker'], ['mongodb', 27017, 'MongoDB', 'local']
    ])
  })

  it('finds nothing when nothing listens', () => {
    expect(mergeCandidates([], [])).toEqual([])
  })
})

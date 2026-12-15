import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'

const DRIVERS = ['pg', 'pg-cursor', 'mysql2', 'mssql', 'mongodb']
const walk = (dir: string): string[] => readdirSync(dir).flatMap((name) => {
  const path = join(dir, name)
  return statSync(path).isDirectory() ? walk(path) : path.endsWith('.ts') ? [path] : []
})
const files = walk('src/main').map((path) => path.replace(/\\/g, '/'))
const source = (path: string) => readFileSync(path, 'utf8')

describe('database drivers stay out of app start', () => {
  it('no main-process file imports a driver statically', () => {
    for (const path of files) {
      for (const driver of DRIVERS) {
        const staticImport = new RegExp(`^import(?!\\s+type)[^\\n]*from '${driver}'|require\\('${driver}'\\)`, 'm')
        expect(staticImport.test(source(path)), `${path} imports ${driver} at load time`).toBe(false)
      }
    }
  })

  it('each driver is imported inside its opener, on first use', () => {
    const loaded = (name: string) => files.filter((path) => source(path).includes(`await import('${name}')`))
    expect(loaded('pg')).toEqual(['src/main/db/pgClient.ts'])
    expect(loaded('mysql2')).toEqual(['src/main/db/mysqlClient.ts'])
    expect(loaded('mssql')).toEqual(['src/main/db/mssqlClient.ts'])
    expect(loaded('mongodb')).toEqual(['src/main/db/mongoClient.ts'])
  })

  it('only the utility entry point reaches the engine files', () => {
    const importers = files.filter((path) => !path.includes('src/main/lsp/') && /from '\.\/(?:host|hostEntry)'|db\/host'/.test(source(path)) && !path.includes('src/main/db/host'))
    expect(importers).toEqual([])
  })

  it('the utility process is bundled as its own entry', () => {
    expect(readFileSync('electron.vite.config.ts', 'utf8')).toContain("dbHost: resolve(__dirname, 'src/main/db/hostEntry.ts')")
  })
})

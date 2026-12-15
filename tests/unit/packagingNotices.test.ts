import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'

const builder = readFileSync('electron-builder.yml', 'utf8')
const notices = readFileSync('THIRD_PARTY_NOTICES.md', 'utf8')

describe('packaging and third-party notices', () => {
  it('ships every spelling of the licence file after the markdown exclusion that would strip them', () => {
    const exclude = builder.indexOf("'!node_modules/**/*.{map,md,markdown}'")
    const keep = builder.indexOf('node_modules/**/{LICENSE,LICENCE,license,licence,License}*.md')
    expect(exclude).toBeGreaterThan(-1)
    expect(keep).toBeGreaterThan(exclude)
  })

  it('lists the notices file once in extraResources', () => {
    expect(builder.match(/from: THIRD_PARTY_NOTICES\.md/g)).toHaveLength(1)
  })

  it('has one monaco section, no pointer to a file that is not shipped, and the database drivers', () => {
    expect(notices.match(/^## monaco-editor/gm)).toHaveLength(1)
    expect(notices).not.toContain('node_modules/monaco-editor/ThirdPartyNotices.txt')
    for (const name of ['pg and pg-cursor', 'mysql2', '## ms (MIT)', 'tedious', 'iconv-lite', '@azure', 'mongodb', 'mssql']) expect(notices).toContain(name)
  })
})

import { describe, expect, it } from 'vitest'
import { azurePullFromJson, isPullUrl, pullCommand, pullRefs } from '../../src/shared/inventoryPulls'
import { parseInventory } from '../../src/shared/inventoryParse'

const lines = (...records: unknown[]): string => records.map((r) => JSON.stringify(r)).join('\n') + '\n'
const T = (second: number): string => new Date(Date.UTC(2026, 11, 2, 9, 0, second)).toISOString()
const MS = (second: number): number => Date.parse(T(second))
const bash = (second: number, id: string, command: string) => ({
  type: 'assistant',
  timestamp: T(second),
  message: { content: [{ type: 'tool_use', id, name: 'Bash', input: { command } }] }
})
const out = (second: number, id: string, text: string, isError = false) => ({
  type: 'user',
  timestamp: T(second),
  message: { content: [{ type: 'tool_result', tool_use_id: id, content: text, ...(isError ? { is_error: true } : {}) }] }
})
const prompt = (second: number, text: string) => ({ type: 'user', timestamp: T(second), message: { content: [{ type: 'text', text }] } })

const GH = 'https://github.com/acme/app/pull/58'
const ADO = 'https://dev.azure.com/Acme/My%20Project/_git/Platforms/pullrequest/4321'

describe('pullRefs', () => {
  it('reads GitHub and Azure DevOps links and gh references, once each', () => {
    const text = `${GH}/files and ${GH} then ✓ Squashed and merged pull request acme/app#57 and ${ADO}?_a=files and https://acme.visualstudio.com/Proj/_git/Repo/pullrequest/9`
    expect(pullRefs(text)).toEqual([
      { url: GH, host: 'github', repo: 'acme/app', number: 58 },
      { url: 'https://github.com/acme/app/pull/57', host: 'github', repo: 'acme/app', number: 57 },
      { url: ADO, host: 'azure', repo: 'My Project/Platforms', number: 4321 },
      { url: 'https://acme.visualstudio.com/Proj/_git/Repo/pullrequest/9', host: 'azure', repo: 'Proj/Repo', number: 9 }
    ])
  })

  it('builds the Azure DevOps link from az repos pr JSON', () => {
    const json = JSON.stringify({ pullRequestId: 77, title: 'x', repository: { name: 'Platforms', webUrl: 'https://dev.azure.com/Acme/Proj/_git/Platforms' }, url: 'https://dev.azure.com/Acme/guid/_apis/git/repositories/guid/pullRequests/77' }, null, 2)
    expect(azurePullFromJson(json)).toEqual({ url: 'https://dev.azure.com/Acme/Proj/_git/Platforms/pullrequest/77', host: 'azure', repo: 'Proj/Platforms', number: 77 })
  })

  it('only opens a whole pull request link', () => {
    expect(isPullUrl(GH)).toBe(true)
    expect(isPullUrl(ADO)).toBe(true)
    expect(isPullUrl('https://evil.example/https://github.com/a/b/pull/1')).toBe(false)
    expect(isPullUrl('javascript:alert(1)')).toBe(false)
  })
})

describe('pullCommand', () => {
  it('tells create, merge, close and look apart, with the title and a bare number', () => {
    expect(pullCommand('gh pr create --title "chore: release 1.12.0" --body "$(cat <<EOF\nx\nEOF\n)"', 1)).toMatchObject({ action: 'open', title: 'chore: release 1.12.0', numbers: [] })
    expect(pullCommand('gh pr merge 57 --squash 2>&1 || gh pr merge 57 --squash --admin', 1)).toMatchObject({ action: 'merge', numbers: [57] })
    expect(pullCommand('gh pr close 3', 1)).toMatchObject({ action: 'close', numbers: [3] })
    expect(pullCommand('gh pr checks 58 --watch', 1)).toMatchObject({ action: 'seen', numbers: [58] })
    expect(pullCommand('az repos pr update --id 4321 --status completed', 1)).toMatchObject({ action: 'merge', numbers: [4321] })
    expect(pullCommand("az repos pr create --title 'Add login' --source-branch f", 1)).toMatchObject({ action: 'open', title: 'Add login' })
    expect(pullCommand('npm test', 1)).toBeNull()
  })
})

describe('pull requests in the inventory', () => {
  it('follows a pull request from gh pr create to a bare gh pr merge, newest first', () => {
    const log = lines(
      prompt(1, 'https://github.com/acme/app/pull/57/files merge and release'),
      bash(2, 'm', 'gh pr merge 57 --squash'),
      out(3, 'm', ''),
      bash(4, 'c', 'gh pr create --title "chore: release 1.12.0" --body "Ships #57"'),
      out(5, 'c', `Warning: 2 uncommitted changes\n${GH}`),
      bash(6, 'k', 'gh pr checks 58 --watch'),
      out(7, 'k', 'All checks passed'),
      bash(8, 'x', 'gh pr merge 58 --squash'),
      out(9, 'x', 'X Pull request acme/app#58 is not mergeable', true)
    )
    expect(parseInventory('claude', log).pulls).toEqual([
      { key: GH, url: GH, host: 'github', repo: 'acme/app', number: 58, title: 'chore: release 1.12.0', state: 'opened', lastAt: MS(8) },
      { key: 'https://github.com/acme/app/pull/57', url: 'https://github.com/acme/app/pull/57', host: 'github', repo: 'acme/app', number: 57, title: '', state: 'merged', lastAt: MS(2) }
    ])
  })

  it('reads Azure DevOps pull requests from az JSON and from links in a connector call', () => {
    const log = lines(
      bash(1, 'a', 'az repos pr create --title "Add login" --source-branch feat --target-branch main -o json'),
      out(2, 'a', JSON.stringify({ pullRequestId: 77, repository: { webUrl: 'https://dev.azure.com/Acme/Proj/_git/Platforms' } })),
      { type: 'assistant', timestamp: T(3), message: { content: [{ type: 'tool_use', id: 'g', name: 'mcp__github__merge_pull_request', input: { owner: 'acme', repo: 'app', pullNumber: 9 } }] } },
      out(4, 'g', JSON.stringify({ merged: true, message: 'Pull Request successfully merged', html_url: 'https://github.com/acme/app/pull/9' }))
    )
    expect(parseInventory('claude', log).pulls.map((pull) => [pull.host, pull.repo, pull.number, pull.title, pull.state])).toEqual([
      ['github', 'acme/app', 9, '', 'merged'],
      ['azure', 'Proj/Platforms', 77, 'Add login', 'opened']
    ])
  })

  it('does not count a pull request a failed create only mentions as opened', () => {
    const log = lines(
      bash(1, 'c', 'gh pr create --title "Fix" --body "Follows https://github.com/acme/app/pull/3"'),
      out(2, 'c', 'a pull request for branch "fix" already exists:\nhttps://github.com/acme/app/pull/4', true)
    )
    expect(parseInventory('claude', log).pulls.map((pull) => [pull.number, pull.state])).toEqual([[4, 'seen'], [3, 'seen']])
  })
})

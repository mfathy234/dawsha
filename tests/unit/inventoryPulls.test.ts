import { describe, expect, it } from 'vitest'
import { azurePullFromJson, isPullUrl, mergePullLists, pullCommand, pullRefs } from '../../src/shared/inventoryPulls'
import { createInventoryParser, parseInventory } from '../../src/shared/inventoryParse'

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
const codexCall = (second: number, id: string, name: string, args: unknown) => ({ type: 'response_item', timestamp: T(second), payload: { type: 'function_call', call_id: id, name, arguments: JSON.stringify(args) } })
const codexOut = (second: number, id: string, output: unknown) => ({ type: 'response_item', timestamp: T(second), payload: { type: 'function_call_output', call_id: id, output } })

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
  it('does not borrow a remote repository across explicit Azure org or project scopes', () => {
    const remote = 'https://dev.azure.com/Acme/Proj/_git/Platforms'
    expect(pullCommand('az repos pr create --org https://dev.azure.com/Other', 1, remote)?.base).toBe('')
    expect(pullCommand('az repos pr create --project Other', 1, remote)?.base).toBe('')
    expect(pullCommand('az repos pr create --org "$OTHER" --project Proj -r Platforms', 1, remote)?.base).toBe('')
    expect(pullCommand('az repos pr create --project Proj -r Platforms', 1, remote)?.base).toBe(remote)
  })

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
  it.each(['exec_command', 'shell'])('passes Codex %s output to PR detection, including failed exit envelopes', name => {
    const args = name === 'shell' ? { command: ['bash', '-lc', 'gh pr create --title Fix'] } : { cmd: 'gh pr create --title Fix' }
    const log = lines(codexCall(1, 'c', name, args), codexOut(2, 'c', 'Process exited with code 0\nFinal output:\n' + GH),
      codexCall(3, 'm', name, name === 'shell' ? { command: ['gh', 'pr', 'merge', '58'] } : { cmd: 'gh pr merge 58' }),
      codexOut(4, 'm', 'Process exited with code 1\nFinal output:\n' + GH))
    expect(parseInventory('codex', log).pulls[0]).toMatchObject({ url: GH, state: 'opened', title: 'Fix' })
  })

  it('scans Codex prompts, replies and non-PR command item output', () => {
    const log = lines(
      { type: 'event_msg', timestamp: T(1), payload: { type: 'user_message', message: GH } },
      { type: 'response_item', timestamp: T(2), payload: { type: 'message', role: 'assistant', content: [{ type: 'output_text', text: ADO }] } },
      { type: 'event_msg', timestamp: T(3), payload: { type: 'item_completed', item: { type: 'CommandExecution', id: 'r', command: 'cat notes.md', exit_code: 0, aggregated_output: 'https://github.com/acme/app/pull/59' } } }
    )
    expect(parseInventory('codex', log).pulls.map(p => p.number)).toEqual([59, 4321, 58])
  })

  it('does not suppress legacy Codex calls just because a message item was completed', () => {
    const log = lines(
      { type: 'event_msg', timestamp: T(1), payload: { type: 'item_completed', item: { type: 'AgentMessage', id: 'a', content: [] } } },
      codexCall(2, 'c', 'exec_command', { cmd: 'gh pr create --title Fix' }), codexOut(3, 'c', GH)
    )
    expect(parseInventory('codex', log).pulls[0]).toMatchObject({ state: 'opened', title: 'Fix' })
  })

  // Connector compatibility fixtures use the same content envelopes as rollout tool results.
  it.each(['claude', 'codex'] as const)('builds Azure MCP API links from repository and project data for %s', agent => {
    const input = { project: 'My Project', repositoryId: 'repo-guid', title: 'Fix' }
    const result = { content: [{ type: 'text', text: JSON.stringify({ pullRequestId: 77, url: 'https://dev.azure.com/Acme/project-guid/_apis/git/repositories/repo-guid/pullRequests/77', repository: { name: 'Platforms', project: { name: 'My Project' } } }) }] }
    const log = agent === 'claude' ? lines(
      { type: 'assistant', timestamp: T(1), message: { content: [{ type: 'tool_use', id: 'c', name: 'mcp__azure-devops__repo_create_pull_request', input }] } },
      { type: 'user', timestamp: T(2), message: { content: [{ type: 'tool_result', tool_use_id: 'c', content: result.content }] } }
    ) : lines({ type: 'event_msg', timestamp: T(2), payload: { type: 'item_completed', item: { type: 'McpToolCall', id: 'c', server: 'azure-devops', tool: 'repo_create_pull_request', arguments: input, result } } })
    expect(parseInventory(agent, log).pulls[0]).toMatchObject({ url: 'https://dev.azure.com/Acme/My%20Project/_git/Platforms/pullrequest/77', state: 'opened', title: 'Fix' })
  })

  it('uses GitHub MCP owner/repo/pull_number inputs even when the result has no URL', () => {
    const log = lines(codexCall(1, 'm', 'mcp__github__merge_pull_request', { owner: 'acme', repo: 'app', pull_number: 58 }), codexOut(2, 'm', { content: [{ type: 'text', text: '{"merged":true}' }] }))
    expect(parseInventory('codex', log).pulls[0]).toMatchObject({ url: GH, state: 'merged' })
  })

  it('does not match an Azure MCP number to a GitHub PR with the same number', () => {
    const log = lines({ type: 'event_msg', timestamp: T(1), payload: { type: 'user_message', message: GH } }, codexCall(2, 'm', 'mcp__azure-devops__repo_complete_pull_request', { pullRequestId: 58 }), codexOut(3, 'm', '{}'))
    expect(parseInventory('codex', log).pulls[0].state).toBe('seen')
    const claude = lines(prompt(1, GH),
      { type: 'assistant', timestamp: T(2), message: { content: [{ type: 'tool_use', id: 'm', name: 'mcp__azure-devops__repo_complete_pull_request', input: { pullRequestId: 58 } }] } }, out(3, 'm', '{}'))
    expect(parseInventory('claude', claude).pulls[0].state).toBe('seen')
  })

  it('reads Azure MCP update status and API URLs with a project supplied by the repository', () => {
    const payload = { pullRequestId: 77, url: 'https://dev.azure.com/Acme/_apis/git/repositories/repo-guid/pullRequests/77', repository: { name: 'Platforms', project: { name: 'Proj' } } }
    const log = lines(codexCall(1, 'm', 'mcp__azure-devops__repo_update_pull_request', { pullRequestId: 77, status: 'completed' }), codexOut(2, 'm', JSON.stringify(payload)))
    expect(parseInventory('codex', log).pulls[0]).toMatchObject({ url: 'https://dev.azure.com/Acme/Proj/_git/Platforms/pullrequest/77', state: 'merged' })
  })

  it('treats serialized MCP error envelopes as seen rather than merged', () => {
    const log = lines(codexCall(1, 'm', 'mcp__github__merge_pull_request', { owner: 'acme', repo: 'app', pull_number: 58 }),
      codexOut(2, 'm', JSON.stringify({ isError: true, content: [{ type: 'text', text: 'Merge failed' }] })))
    expect(parseInventory('codex', log).pulls[0]).toMatchObject({ state: 'seen' })
  })

  it('reads nested Codex metadata exit codes before applying a merge', () => {
    const log = lines(codexCall(1, 'm', 'exec_command', { cmd: 'gh pr merge 58 --repo acme/app' }),
      codexOut(2, 'm', JSON.stringify({ output: 'Merge failed', metadata: { exit_code: 1 } })))
    expect(parseInventory('codex', log).pulls[0]).toMatchObject({ url: GH, state: 'seen' })
  })

  it('waits for a running Codex command and treats a later polling failure as seen', () => {
    const parser = createInventoryParser('codex')
    parser.feed(lines(codexCall(1, 'm', 'exec_command', { cmd: 'gh pr merge 58 --repo acme/app' }),
      codexOut(2, 'm', 'Process running with session ID 123\nOutput:\n' + GH)))
    expect(parser.snapshot().pulls[0].state).toBe('seen')
    parser.feed(lines(codexCall(3, 'p', 'write_stdin', { session_id: 123, chars: '' }),
      codexOut(4, 'p', 'Process exited with code 1\nOutput:\nMerge failed')))
    expect(parser.snapshot().pulls[0].state).toBe('seen')
  })

  it('applies a successful polled create to the link printed before the command finished', () => {
    const parser = createInventoryParser('codex')
    parser.feed(lines(codexCall(1, 'c', 'exec_command', { cmd: 'gh pr create --title Fix' }), codexOut(2, 'c', { session_id: 123, output: GH })))
    expect(parser.snapshot().pulls[0].state).toBe('seen')
    parser.feed(lines(codexCall(3, 'p', 'write_stdin', { session_id: 123, chars: '' }), codexOut(4, 'p', { exit_code: 0, output: 'Done' })))
    expect(parser.snapshot().pulls[0]).toMatchObject({ url: GH, state: 'opened', title: 'Fix' })
  })

  it('does not read repository flags from inside a quoted description', () => {
    const command = 'az repos pr create --description "Use --org https://dev.azure.com/Wrong --project Wrong -r Wrong" --org https://dev.azure.com/Acme --project Proj -r Platforms --query pullRequestId -o tsv'
    expect(parseInventory('claude', lines(bash(1, 'c', command), out(2, 'c', '77'))).pulls[0].url).toBe('https://dev.azure.com/Acme/Proj/_git/Platforms/pullrequest/77')
  })

  // Sanitized shapes from the local rollout logs: projected az JSON, TSV and reply links.
  it('uses Azure command flags for projected id JSON, without treating a body link as the created PR', () => {
    const command = [
      'az repos pr create --org https://dev.azure.com/Acme --project "My Project" --repository Platforms \\',
      '  --title "Fix" --description "Follows https://github.com/acme/app/pull/3" --query "{id:pullRequestId,status:status}" -o json'
    ].join('\n')
    const pulls = parseInventory('claude', lines(bash(1, 'a', command), out(2, 'a', '{"id":77,"status":"active"}'))).pulls
    expect(pulls.map(p => [p.url, p.state, p.title])).toEqual([
      ['https://dev.azure.com/Acme/My%20Project/_git/Platforms/pullrequest/77', 'opened', 'Fix'],
      ['https://github.com/acme/app/pull/3', 'seen', '']
    ])
  })

  it('uses the structured result id rather than a same-host link in the result description', () => {
    const command = 'az repos pr create --org https://dev.azure.com/Acme --project Proj -r Platforms --title Fix'
    const output = JSON.stringify({ description: 'Follows https://dev.azure.com/Acme/Proj/_git/Platforms/pullrequest/3', pullRequestId: 77, repository: { webUrl: 'https://dev.azure.com/Acme/Proj/_git/Platforms' } })
    const pulls = parseInventory('claude', lines(bash(1, 'c', command), out(2, 'c', output))).pulls
    expect(pulls.find(p => p.number === 77)?.state).toBe('opened')
    expect(pulls.find(p => p.number === 3)).toMatchObject({ state: 'seen', title: '' })
  })

  it('reads bare Azure create output, but never invents a missing organization or project', () => {
    const command = 'az repos pr create --org https://dev.azure.com/Acme --project Proj -r Platforms --query pullRequestId -o tsv'
    expect(parseInventory('claude', lines(bash(1, 'a', command), out(2, 'a', '77\r\n'))).pulls[0]).toMatchObject({ number: 77, repo: 'Proj/Platforms', state: 'opened' })
    expect(parseInventory('claude', lines(bash(1, 'a', 'az repos pr create -r Platforms --query pullRequestId -o tsv'), out(2, 'a', '77'))).pulls).toEqual([])
  })

  it('reads two Azure creates in one command, each with its own id and an $ORG set earlier', () => {
    const command = [
      'ORG=https://dev.azure.com/Acme',
      'cd ~/Work/Infra && git push -q -u origin chore/x',
      'az repos pr create --org $ORG --project Proj --repository Infra --source-branch chore/x --target-branch develop --title "style: infra" --query pullRequestId -o tsv',
      'cd ~/Work/HR && az repos pr create --org ${ORG} --project Proj --repository "Microtec HR" --title "style: hr" --query pullRequestId -o tsv'
    ].join('\n')
    const pulls = parseInventory('claude', lines(bash(1, 'a', command), out(2, 'a', '14617\r\n14618'))).pulls
    expect(pulls.map(p => [p.number, p.repo, p.state, p.title]).sort()).toEqual([[14617, 'Proj/Infra', 'opened', 'style: infra'], [14618, 'Proj/Microtec HR', 'opened', 'style: hr']])
  })

  describe('mergePullLists', () => {
    const entry = (state: 'seen' | 'opened' | 'closed' | 'merged', lastAt: number, title = '') => ({ key: 'k', url: 'u', host: 'github' as const, repo: 'a/b', number: 1, title, state, lastAt })
    it('takes the newer state, so a reopened PR is not stuck as closed', () => {
      expect(mergePullLists([[entry('closed', 1, 'Old')], [entry('opened', 2, 'New')]])[0]).toMatchObject({ state: 'opened', title: 'New', lastAt: 2 })
    })
    it('keeps the older state when the newer one only looked at it', () => {
      expect(mergePullLists([[entry('merged', 1, 'Fix')], [entry('seen', 2)]])[0]).toMatchObject({ state: 'merged', title: 'Fix', lastAt: 2 })
    })
  })

  describe('shell variables that change before a PR command', () => {
    const merged = (command: string, output = 'ok') => parseInventory('claude', lines(bash(1, 'a', command), out(2, 'a', output))).pulls
    it('drops a name reassigned to a value that cannot be read', () => {
      expect(merged('REPO=a/x; REPO=$(cat repo.txt); gh pr merge 5 --repo $REPO --squash')).toEqual([])
      expect(merged('export REPO=a/x; export REPO=`cat repo.txt`; gh pr merge 5 --repo $REPO --squash')).toEqual([])
      expect(merged('REPO=a/x; REPO=$OTHER; gh pr merge 5 --repo $REPO --squash')).toEqual([])
    })
    it('drops a name that was unset', () => {
      expect(merged('REPO=a/x; unset REPO; gh pr merge 5 --repo $REPO --squash')).toEqual([])
    })
    it('still reads a name that was set to a plain value last', () => {
      expect(merged('REPO=a/x; REPO=b/y; gh pr merge 5 --repo $REPO --squash').map(p => p.repo)).toEqual(['b/y'])
    })
    it('does not attribute a PR in a loop to the value set before the loop', () => {
      expect(merged('REPO=a/x; for r in b/y c/z; do REPO=$r; gh pr create --repo $REPO --title t; gh pr merge 5 --repo $REPO; done')).toEqual([])
      expect(merged('REPO=a/x; while read r; do REPO=$r; gh pr merge 5 --repo $REPO; done < repos.txt')).toEqual([])
    })
    it('does not trust a name assigned inside a loop after the loop ends', () => {
      expect(merged('for r in b/y; do REPO=$r; done; gh pr merge 5 --repo $REPO --squash')).toEqual([])
    })
  })

  it('does not let a batched merge in another repository claim the link another command printed', () => {
    const command = 'cd ~/a && gh pr create --repo acme/a --title A; cd ~/b && gh pr merge --squash'
    const pulls = parseInventory('claude', lines(bash(1, 'a', command), out(2, 'a', 'https://github.com/acme/a/pull/7'))).pulls
    expect(pulls.map(p => [p.url, p.state])).toEqual([['https://github.com/acme/a/pull/7', 'seen']])
  })

  it('does not guess which of two creates printed an id when the count does not match', () => {
    const command = 'az repos pr create --org https://dev.azure.com/Acme --project Proj -r One --query pullRequestId -o tsv; az repos pr create --org https://dev.azure.com/Acme --project Proj -r Two --query pullRequestId -o tsv'
    expect(parseInventory('claude', lines(bash(1, 'a', command), out(2, 'a', '77'))).pulls).toEqual([])
  })

  it('reads every Azure table/list JSON row rather than joining the first id to another repository', () => {
    const command = 'az repos pr list --org https://dev.azure.com/Acme --project Proj -r Platforms --query "[].{id:pullRequestId,title:title}" -o table'
    const table = 'Id    Title\r\n----  -----\r\n77    First\r\n78    Second'
    expect(parseInventory('claude', lines(bash(1, 'a', command), out(2, 'a', table))).pulls.map(p => [p.number, p.state])).toEqual([[78, 'seen'], [77, 'seen']])
    const rows = [{ pullRequestId: 77, repository: { webUrl: 'https://dev.azure.com/Acme/Proj/_git/One' } }, { pullRequestId: 78, repository: { webUrl: 'https://dev.azure.com/Acme/Proj/_git/Two' } }]
    expect(parseInventory('claude', lines(bash(1, 'a', 'az repos pr list -o json'), out(2, 'a', JSON.stringify(rows)))).pulls.map(p => [p.number, p.repo])).toEqual([[78, 'Proj/Two'], [77, 'Proj/One']])
  })

  it('scans assistant replies and unrelated tool results as seen, including encoded Azure links', () => {
    const reply = { type: 'assistant', timestamp: T(3), message: { content: [{ type: 'text', text: `Created ${ADO}?_a=files` }] } }
    const pulls = parseInventory('claude', lines(bash(1, 'r', 'cat notes.md'), out(2, 'r', GH), reply)).pulls
    expect(pulls.map(p => [p.url, p.state])).toEqual([[ADO, 'seen'], [GH, 'seen']])
  })

  it('scans links in non-PR tool inputs even if no result was recorded', () => {
    expect(parseInventory('claude', lines(bash(1, 'r', 'printf "' + GH + '" > notes.md'))).pulls[0]).toMatchObject({ url: GH, state: 'seen' })
  })

  it('does not execute a PR command printed as quoted shell data', () => {
    const log = lines(bash(1, 'p', "printf '%s' 'gh pr merge 58 --repo acme/app --squash'"), out(2, 'p', 'gh pr merge 58 --repo acme/app --squash'))
    expect(parseInventory('claude', log).pulls).toEqual([])
  })

  it('selects the executed Azure command ahead of gh commands quoted in its description', () => {
    const log = lines(bash(1, 'c', 'az repos pr create --org https://dev.azure.com/Acme --project Proj -r Platforms --title Fix --description "Run gh pr merge 58 later" --query pullRequestId -o tsv'), out(2, 'c', '77'))
    expect(parseInventory('claude', log).pulls[0]).toMatchObject({ number: 77, state: 'opened', title: 'Fix' })
  })

  it('does not associate the same Azure number with a different explicitly named organization', () => {
    const log = lines(prompt(1, ADO), bash(2, 'm', 'az repos pr update --org https://dev.azure.com/Other --id 4321 --status completed'), out(3, 'm', ''))
    expect(parseInventory('claude', log).pulls[0].state).toBe('seen')
  })

  it('reads structured Claude tool results alongside their display text', () => {
    const result = { ...out(2, 'a', 'Pull request created'), toolUseResult: { pullRequestId: 77, repository: { webUrl: 'https://dev.azure.com/Acme/Proj/_git/Platforms' } } }
    expect(parseInventory('claude', lines(bash(1, 'a', 'az repos pr create --title Fix'), result)).pulls[0]).toMatchObject({ number: 77, state: 'opened' })
  })

  it('normalizes Azure credential-style organization links without retaining the user info', () => {
    const link = 'https://Acme@dev.azure.com/Acme/My%20Project/_git/Platforms/pullrequest/4321?_a=files'
    expect(pullRefs(link)).toEqual([{ url: ADO, host: 'azure', repo: 'My Project/Platforms', number: 4321 }])
  })

  it('reads gh list JSON and current-branch merge output without applying the merge to related links', () => {
    const log = lines(
      bash(1, 'l', 'gh pr list --repo acme/app --json number,title,url'),
      out(2, 'l', '[{"number":58,"title":"Fix","url":"https://github.com/acme/app/pull/58"},{"number":59,"url":"https://github.com/acme/app/pull/59"}]'),
      bash(3, 'm', 'gh pr merge --squash'),
      out(4, 'm', 'Squashed and merged pull request acme/app#58\nRelated https://github.com/acme/app/pull/59')
    )
    expect(parseInventory('claude', log).pulls.find(p => p.number === 58)?.state).toBe('merged')
    expect(parseInventory('claude', log).pulls.find(p => p.number === 59)?.state).toBe('seen')
  })

  it('applies an earlier merge after a later reply supplies its missing link', () => {
    const parser = createInventoryParser('claude')
    parser.feed(lines(bash(1, 'm', 'az repos pr update --org https://dev.azure.com/Acme --id 4321 --status completed'), out(2, 'm', '{"status":"completed"}')))
    parser.feed(lines({ type: 'assistant', timestamp: T(3), message: { content: [{ type: 'text', text: ADO }] } }))
    expect(parser.snapshot().pulls[0]).toMatchObject({ url: ADO, state: 'merged' })
  })

  it('keeps newest-first order when a late link resolves an earlier command in any feed chunk', () => {
    const first = lines(bash(1, 'm', 'az repos pr update --org https://dev.azure.com/Acme --id 4321 --status completed'), out(2, 'm', ''),
      { type: 'assistant', timestamp: T(3), message: { content: [{ type: 'text', text: ADO }] } })
    const last = lines(prompt(4, GH))
    const parser = createInventoryParser('claude')
    parser.feed(first)
    parser.snapshot()
    parser.feed(last)
    expect(parseInventory('claude', first + last).pulls.map(p => p.number)).toEqual([58, 4321])
    expect(parser.snapshot().pulls).toEqual(parseInventory('claude', first + last).pulls)
  })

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

import { describe, expect, it } from 'vitest'
import type { Workspace } from '../../src/shared/http/types'
import { addTarget, hitValue, locateVariable, secretName, withCollectionValue, withCurrentValue, withNewCollectionVariable, withNewVariable } from '../../src/shared/http/variableScope'
import { describeVariables } from '../../src/main/http/describeVariables'
import { splitVariables } from '../../src/renderer/http/variableTokens'

const workspace: Workspace = {
  projectDir: null,
  collections: [{ id: 'c', name: 'Shop', dir: '', auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, variables: [{ key: 'v', value: 'collection', enabled: true }, { key: 'path', value: '/api', enabled: true }, { key: 'off', value: 'x', enabled: false }], order: [], folders: {}, requests: {} }],
  environments: [{ id: 'e', name: 'dev', variables: [{ key: 'v', type: 'default', currentValue: '', sharedValue: 'env', enabled: true }, { key: 'token', type: 'secret', currentValue: '', sharedValue: '', enabled: true }] }],
  globals: [{ key: 'v', type: 'default', currentValue: 'global', sharedValue: '', enabled: true }, { key: 'host', type: 'default', currentValue: 'local', sharedValue: 'shared', enabled: true }],
  activeEnvironmentId: 'e'
}

describe('HTTP variable scope', () => {
  it('finds a name in the environment, then the collection, then globals, skipping disabled rows', () => {
    const env = locateVariable(workspace, 'c', 'e', 'v')
    expect(env.source).toBe('environment')
    expect(env.source === 'environment' && env.environment.name).toBe('dev')
    expect(hitValue(env)).toBe('env')
    const fromCollection = locateVariable(workspace, 'c', 'e', 'path')
    expect(fromCollection.source === 'collection' && fromCollection.collection.name).toBe('Shop')
    expect(hitValue(locateVariable(workspace, 'c', 'e', 'host'))).toBe('local')
    expect(locateVariable(workspace, 'c', 'e', 'off').source).toBe('unset')
    expect(locateVariable(workspace, null, null, '$guid').source).toBe('built-in')
    expect(locateVariable(null, null, null, 'v').source).toBe('unset')
  })

  it('keeps main describing variables the same way, with secrets hidden', () => {
    expect(describeVariables(workspace, 'c', 'e', ['v', 'token', 'path', 'nope', '$guid'])).toEqual([
      { name: 'v', value: 'env', secret: false, source: 'environment' },
      { name: 'token', value: null, secret: true, source: 'environment' },
      { name: 'path', value: '/api', secret: false, source: 'collection' },
      { name: 'nope', value: null, secret: false, source: 'unset' },
      { name: '$guid', value: null, secret: false, source: 'built-in' }
    ])
    expect(secretName('apiToken')).toBe(true)
    expect(secretName('tokenType')).toBe(false)
  })

  it('adds to the active environment, else the collection, else globals', () => {
    expect(addTarget(workspace, 'c', 'e')).toMatchObject({ kind: 'environment', environment: { id: 'e' } })
    expect(addTarget(workspace, 'c', null)).toMatchObject({ kind: 'collection', collection: { id: 'c' } })
    expect(addTarget(workspace, null, null)).toEqual({ kind: 'globals' })
  })

  it('edits and adds values without touching the input lists', () => {
    const variables = workspace.environments[0].variables
    const edited = withCurrentValue(variables, 'v', 'mine')
    expect(edited[0]).toMatchObject({ currentValue: 'mine', sharedValue: 'env' })
    expect(variables[0].currentValue).toBe('')
    expect(withNewVariable(variables, 'baseUrl', 'http://x').at(-1)).toEqual({ key: 'baseUrl', type: 'default', sharedValue: 'http://x', currentValue: 'http://x', enabled: true })
    expect(withNewVariable(variables, 'token', 'abc')[1]).toMatchObject({ currentValue: 'abc', sharedValue: '' })
    const kv = workspace.collections[0].variables
    expect(withCollectionValue(kv, 'path', '/v2')[1].value).toBe('/v2')
    expect(withNewCollectionVariable(kv, 'off', 'y')[2]).toEqual({ key: 'off', value: 'y', enabled: true })
    expect(withNewCollectionVariable(kv, 'id', '7')).toHaveLength(4)
    expect(kv).toHaveLength(3)
  })

  it('splits text into plain parts and variables', () => {
    expect(splitVariables('{{baseUrl}}/items/{{ id }}?q=1')).toEqual([
      { text: '{{baseUrl}}', name: 'baseUrl' },
      { text: '/items/', name: null },
      { text: '{{ id }}', name: 'id' },
      { text: '?q=1', name: null }
    ])
    expect(splitVariables('plain')).toEqual([{ text: 'plain', name: null }])
    expect(splitVariables('')).toEqual([])
  })
})

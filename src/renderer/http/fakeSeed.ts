import type { Collection, EnvVariable, Environment, HttpRequest, KeyValue } from '../../shared/http/types'
import { blankRequest } from './requestModel'

const row = (key: string, value: string, enabled = true, description = ''): KeyValue => ({ key, value, enabled, description })
const variable = (key: string, sharedValue: string, type: 'default' | 'secret' = 'default', currentValue = sharedValue): EnvVariable => ({ key, type, sharedValue: type === 'secret' ? '' : sharedValue, currentValue, enabled: true })

function make(id: string, name: string, method: HttpRequest['method'], url: string, extra: Partial<HttpRequest> = {}): HttpRequest {
  return { ...blankRequest(name), id, method, url, ...extra }
}

const tests = "pm.test('Status is 200', () => pm.response.to.have.status(200))\npm.test('Returns three services', () => {\n  pm.expect(pm.response.json().items).to.have.length(3)\n})"

export function seedCollections(projectDir: string | null): Collection[] {
  const base = projectDir ? `${projectDir}/.dawsha/http` : '~/dawsha/http'
  const scripts = { preRequest: '', postResponse: '' }
  const stock: Collection = {
    id: 'col-stock',
    name: 'Service stock',
    dir: `${base}/service-stock`,
    auth: { type: 'oauth2', grant: 'password', tokenUrl: '{{baseUrl}}/connect/token', clientId: 'admin', username: '{{user}}', password: '{{password}}', scope: 'openid profile api', tokenVariable: 'token' },
    scripts,
    variables: [],
    order: ['fld-stock'],
    folders: { 'fld-stock': { id: 'fld-stock', name: 'Stock', auth: { type: 'inherit' }, scripts, order: ['req-list', 'req-get', 'req-purchase', 'req-settings', 'req-movements'] } },
    requests: {
      'req-list': make('req-list', 'List stock', 'GET', '{{baseUrl}}/api/v1/service-stock', {
        params: [row('page', '1', true, 'Page number'), row('pageSize', '20'), row('serviceType', 'Sms', false, 'Ocr, Sms or WhatsApp')],
        headers: [row('X-Tenant', '{{tenant}}'), row('Accept', 'application/json')],
        scripts: { preRequest: '', postResponse: tests },
        examples: [{ id: 'ex-1', name: '200 three services', status: 200, headers: [], body: '{"items":[]}' }, { id: 'ex-2', name: '401 expired token', status: 401, headers: [], body: '{}' }]
      }),
      'req-get': make('req-get', 'Get one service', 'GET', '{{baseUrl}}/api/v1/service-stock/:serviceType', { pathVariables: [row('serviceType', 'Sms')], headers: [row('X-Tenant', '{{tenant}}')] }),
      'req-purchase': make('req-purchase', 'Purchase SMS', 'POST', '{{baseUrl}}/api/v1/service-stock/purchase', {
        headers: [row('X-Tenant', '{{tenant}}'), row('Content-Type', 'application/json'), row('Idempotency-Key', '{{$guid}}')],
        body: { type: 'raw', language: 'json', text: '{\n  "serviceType": "Sms",\n  "quantity": 5,\n  "unitCost": 2.5\n}' },
        examples: [{ id: 'ex-3', name: '200 purchased', status: 200, headers: [], body: '{"ok":true}' }]
      }),
      'req-settings': make('req-settings', 'Update settings', 'PUT', '{{baseUrl}}/api/v1/service-stock/settings/Sms', {
        headers: [row('Content-Type', 'application/json')],
        body: { type: 'raw', language: 'json', text: '{\n  "lowStockThreshold": 10,\n  "alertsEnabled": true\n}' }
      }),
      'req-movements': make('req-movements', 'Movements', 'GET', '{{baseUrl}}/api/v1/service-stock/movements', { params: [row('serviceType', 'Sms')] })
    }
  }
  const auth: Collection = {
    id: 'col-auth',
    name: 'Auth',
    dir: `${base}/auth`,
    auth: { type: 'none' },
    scripts,
    variables: [],
    order: ['req-token'],
    folders: {},
    requests: {
      'req-token': make('req-token', 'Get token (password)', 'POST', '{{baseUrl}}/connect/token', {
        auth: { type: 'none' },
        body: { type: 'urlencoded', fields: [row('grant_type', 'password'), row('client_id', 'admin'), row('username', '{{user}}'), row('password', '{{password}}')] }
      })
    }
  }
  return [stock, auth]
}

export function seedEnvironments(): Environment[] {
  const envs = (id: string, name: string, base: string): Environment => ({
    id,
    name,
    variables: [variable('baseUrl', base), variable('tenant', 'demo'), variable('token', '', 'secret', 'eyJhbGciOiJSUzI1NiIs'), variable('user', 'admin@demo.local'), variable('password', '', 'secret', 'P@ssw0rd')]
  })
  return [envs('env-local', 'local', 'https://localhost:2007'), envs('env-dev', 'dev', 'https://api.dev.example.com'), envs('env-stage', 'stage', 'https://api.stage.example.com')]
}

export const seedGlobals = (): EnvVariable[] => [variable('timeout', '30000'), variable('userAgent', 'Dawsha/1.14')]

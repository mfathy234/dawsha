import type { AccountStatus, DevopsApi, DevopsResult } from '../../shared/devops'
import { api } from '../api'
import { createFakeDevops } from './fakeDevops'
import { watchedDeliveryPr, isAzurePr, type PrWatchState } from '../../shared/prWatch'

export const DEVOPS_FAKE_FLAG = 'dawsha.devops.fake'
let fake: ReturnType<typeof createFakeDevops> | undefined

export function usingFakeDevops(): boolean {
  if (!api.devops?.testFakeEnabled) return false
  try { return localStorage.getItem(DEVOPS_FAKE_FLAG) === '1' } catch { return false }
}

export function devops(): DevopsApi {
  if (!usingFakeDevops()) return api.devops
  if (!fake) {
    fake = createFakeDevops()
    ;(window as Window & { __dawshaDevopsFake?: typeof fake }).__dawshaDevopsFake = fake
  }
  return fake.api
}

export function fakeWatchedPr(projectId: string, branch: string | null, id: number | null): PrWatchState | null {
  devops()
  const pr = fake?.branchPr(projectId, branch, id)
  return pr ? watchedDeliveryPr(isAzurePr(pr.url) ? 'azure' : 'github', pr) : null
}

export async function unwrap<T>(request: Promise<DevopsResult<T>>): Promise<T> {
  const response = await request
  if (!response.ok) throw new Error(response.error)
  return response.value
}

export function accountText(account: AccountStatus): string {
  if (account.invalidToken) return 'The personal access token is invalid or expired.'
  switch (account.state) {
    case 'connected': return `Connected through ${account.via === 'token' ? 'a personal access token' : 'the CLI'}${account.account ? ` as ${account.account}` : ''}.`
    case 'signedOut': return 'Signed out. Run the command and check again.'
    case 'cliMissing': return `CLI missing. Install the ${account.provider === 'github' ? 'GitHub' : 'Azure'} CLI.`
    case 'missingPermission': return 'Missing permission to read the project.'
    case 'unavailable': return 'Connection unavailable. Check again.'
  }
}

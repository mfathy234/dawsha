import type { HttpApi } from '../../shared/http/api'
import { createFakeHttpApi, type FakeHttpApi } from './fakeHttpApi'

export const FAKE_FLAG = 'dawsha.http.fake'

interface FakeWindow {
  __dawshaHttpFake?: FakeHttpApi
}

let fake: FakeHttpApi | null = null

function wantsFake(): boolean {
  try {
    return window.localStorage.getItem(FAKE_FLAG) === '1'
  } catch {
    return false
  }
}

export function http(): HttpApi {
  const real = (window.gridApi as unknown as { http?: HttpApi }).http
  if (real && !wantsFake()) return real
  if (!fake) {
    fake = createFakeHttpApi()
    ;(window as unknown as FakeWindow).__dawshaHttpFake = fake
  }
  return fake
}

export const usingFake = (): boolean => (window.gridApi as unknown as { http?: HttpApi }).http === undefined || wantsFake()

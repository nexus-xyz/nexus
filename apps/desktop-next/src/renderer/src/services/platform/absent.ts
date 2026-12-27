import { type Gateway, GatewayError } from '@shared/gateway'
import { readJson, writeJson } from '../persist'

// The page is new for everybody at once, and the Gateway of a release is older (docs/WEB.md). It says in no word that it
// lacks these, only with a 404, and each of those is a red line in the browser's log. So its answer is remembered: the
// next pages of a day do not ask, and what comes with a release is there a day later at the latest.

const MAYBE = /^\/v1\/(client-notices|plan-logins)$/
const DAY = 86_400_000
const key = (path: string) => `absent:${path}`

/** Reads of `gateway` that an older one lacks fail from then on as they did, without a call. */
export function asksOnce(gateway: Gateway): void {
  const get = gateway.get.bind(gateway)
  gateway.get = async <T>(path: string): Promise<T> => {
    if (!MAYBE.test(path)) return get<T>(path)
    const since = Date.now() - readJson(key(path), 0)
    if (since >= 0 && since < DAY) throw new GatewayError('This server does not have it.', 404, 'not_found', null)
    try {
      return await get<T>(path)
    } catch (error) {
      if (error instanceof GatewayError && error.status === 404) writeJson(key(path), Date.now())
      throw error
    }
  }
}

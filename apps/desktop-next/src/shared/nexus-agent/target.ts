import { agentBase, agentEnv } from '../agentApi'
import type { Gateway } from '../gateway'
import type { AgentTarget } from './call'

/** Where the person's agent service answers, beside this Gateway. Undefined: they have none here. On the website it is
 * the website's own server, which adds the token (docs/WEB.md): the page has none, and says whose it is. */
export function agentTarget(gateway: Gateway): AgentTarget | undefined {
  if (gateway.byCookie) return gateway.agent ? { base: gateway.agent, token: null, client: gateway.client, named: gateway.headers(), heard: (status, code) => gateway.heed(status, code) } : undefined
  const base = agentBase(gateway.base, agentEnv())
  return base ? { base, token: gateway.token, client: 'desktop' } : undefined
}

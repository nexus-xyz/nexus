import { agentCall } from '@shared/nexus-agent/call'
import { agentTarget } from '@shared/nexus-agent/target'
import { list, obj, str } from '@shared/rest/read'
import type { Auth } from '../auth'
import type { LocalService } from '../local'
import { computerId } from '../plans/bots'
import { engineFor } from './engine'
import { fileStore } from './kept'
import { LocalTurns } from './turns'

// The person's local bots, in the host process: their turns run in the engine on this computer (./turns.ts).

/** The model that answers in the person's Nexus chat, as `/agent/ask` uses it. */
async function nexusModel(auth: Pick<Auth, 'gateway'>) {
  const answer = await agentCall(() => agentTarget(auth.gateway))('GET', '/agent/model')
  if (answer.status < 200 || answer.status >= 300) return undefined
  const body = obj(answer.body)
  return { model: str(body.model), models: list(body, 'models').map((one) => ({ id: str(one.id), maker: str(one.maker) })) }
}

export function localTurns(auth: Pick<Auth, 'account' | 'gateway'>, local: Pick<LocalService, 'view' | 'ask' | 'agents'>): LocalTurns {
  return new LocalTurns({
    rest: () => (auth.account && auth.gateway.token ? auth.gateway : undefined),
    scope: () => {
      const { account } = auth
      return account?.user ? `${account.gateway}|${account.org ?? ''}|${account.user}` : undefined
    },
    engine: engineFor({ ready: () => local.view.state === 'ready', ask: (name, args) => local.ask(name, args) }, () => nexusModel(auth)),
    store: fileStore(),
    computer: computerId,
    // Only the bots whose agent is installed here: a turn for another would fail.
    agents: async () => (await local.agents())?.filter(({ install }) => install.state === 'installed').map(({ agent }) => agent),
  })
}

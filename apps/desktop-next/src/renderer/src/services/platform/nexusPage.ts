import type { Gateway } from '@shared/gateway'
import { type AgentCall, agentCall } from '@shared/nexus-agent/call'
import { type Keep, NexusServer } from '@shared/nexus-agent/server'
import { agentTarget } from '@shared/nexus-agent/target'
import { servedTransport } from '@shared/served'
import { forget, readJson, writeJson } from '../persist'
import { site } from '../site'
import { nexusBook } from './nexusBook'

// The translator of src/shared/nexus-agent in the page itself: on the website, whose server puts the token on each of its
// calls (docs/WEB.md), and on the fake, which needs none. The desktop runs it in the host, where the token is.

const KEPT = 'nexus.conversation'
const onFake: Keep = { read: () => sessionStorage.getItem(KEPT) ?? undefined, write: (id) => (id ? sessionStorage.setItem(KEPT, id) : sessionStorage.removeItem(KEPT)) }

/** For each person and organization, so that all their tabs go on in the same conversation. Its id only, none of its
 * words. A sign-out forgets it (services/forgetPerson.ts). */
const PERSONS = 'nexus-conversation|'
const forPerson = (user: () => string | undefined, org: string): Keep => {
  const key = () => (user() === undefined ? undefined : `${PERSONS}${user()}|${org}`)
  return {
    read: () => (key() ? readJson<string | undefined>(key()!, undefined) : undefined),
    write: (id) => {
      const at = key()
      if (at) id ? writeJson(at, id) : forget(at)
    },
  }
}

/** The browser breaks off each call of a page that goes away, and the page hears that before it is gone. That says nothing
 * about the question, and the next page would read it as a verdict. So nothing is said, unless the page stays after all. */
let left = 0
if (site) for (const name of ['beforeunload', 'pagehide']) addEventListener(name, () => void (left = Date.now()))
const STAYS_MS = 5_000
const quietAtTheEnd =
  (send: AgentCall): AgentCall =>
  async (...asked) => {
    const answer = await send(...asked)
    if (answer.status === 0 && Date.now() - left < STAYS_MS) await new Promise((next) => setTimeout(next, STAYS_MS))
    return answer
  }

let server: NexusServer | undefined

/** `user`: who is signed in on the website, by their id at Gateway. */
export function nexusPage(gateway: Gateway, user: () => string | undefined) {
  const own = async () => {
    // What the browser keeps is kept by person, so it has to be known who it is.
    while (site && !user()) await new Promise((next) => setTimeout(next, 100))
    return agent()
  }
  const agent = () =>
    agentTarget(gateway)
      ? (server ??= new NexusServer({
          call: quietAtTheEnd(agentCall(() => agentTarget(gateway))),
          version: gateway.client,
          surface: site ? 'web' : 'desktop',
          // Only the desktop app on a Mac opens Messages. The fake does as that one does.
          texts: !site,
          keep: site ? forPerson(user, site.org) : onFake,
          book: site ? nexusBook(user()!, site.org) : undefined,
        }))
      : undefined
  return servedTransport(own)
}

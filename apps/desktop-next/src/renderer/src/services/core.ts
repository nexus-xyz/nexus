import type { CoreServerName } from '@shared/core'
import type { Client, Status } from '@shared/nexus-kit/protocol/client'
import type { UiRequest } from '@shared/nexus-kit/protocol/types'
import { Limits, PatientClient } from './limits'
import { platform } from './platform'

// The core protocol's clients, one per server for the whole window. Models call them, features call models.

const clients = new Map<CoreServerName, PatientClient>()
/** What the cloud holds back, because the person has much open. */
export const limits = new Limits()
/** What the servers' logs call this app. The website's build has a name of its own (vite.site.config.ts). */
const NAME = import.meta.env.VITE_NEXUS_CLIENT ?? 'nexus-desktop-electron'
/** What this page does for an agent: the card for a secret (features/session). The card shows from the session's prompt,
 *  so the request itself needs nothing. */
const SCREEN_WORK = { secret: () => {} }
/** What answers an agent's window command (features/agent-window). Until it is there, each one is refused at once: the
 *  engine must never wait for this page. */
let windowWork = (request: UiRequest): void => void core('local').call('answerUiRequest', { request: request.id, answer: { error: { code: 'ui_unavailable', message: 'The Nexus window is still opening. Try again in a moment.' } } }).catch(() => {})
export const doWindowWork = (work: (request: UiRequest) => void) => void (windowWork = work)
/** On this computer it also shows the review of an agent that is the person's own (features/session/components/OwnAgent.tsx).
 *  Only an app that says so is asked for one, and sees the sessions of such agents. It does an agent's window commands
 *  too: only the engine here runs app actions, so only it sends them. */
const HERE = { ...SCREEN_WORK, customAgents: () => {}, window: (request: UiRequest) => windowWork(request) }

/** The client for `server`. It connects on first use and stays connected. */
export function core(server: CoreServerName): Client {
  let client = clients.get(server)
  if (!client) {
    const transport = platform().core(server)
    client = new PatientClient({ client: { name: NAME, version: __APP_VERSION__ }, screenWork: server === 'local' ? HERE : SCREEN_WORK }, server === 'cloud' ? limits.on(transport) : transport, server === 'cloud' ? limits.calls : undefined)
    clients.set(server, client)
    client.statusChanges((status) => {
      if (server === 'cloud') heardCloud(status)
      const hello = clients.get(server)?.hello()
      if (status.kind !== 'up' || !hello) return
      const ahead = Date.parse(hello.now) - Date.now()
      aheads.set(server, ahead)
      if (server !== 'nexus') skew = ahead
    })
  }
  return client
}

/** The server is there, and does not serve this organization yet. Not `server_error`, which means that nobody is served. */
export const refusesOrg = (status: Status) => status.kind === 'stopped' && status.error?.code === 'core_socket_off'
const HOUR = 3_600_000
let refused: { at: number; timer: ReturnType<typeof setTimeout> } | undefined
let tellRefused: (refused: boolean) => void = () => {}
/** Hears whether the cloud refuses the organization of now. It stays so while the app looks again. */
export const onCloudRefused = (tell: (refused: boolean) => void) => {
  let told = false
  // Only what changed here: the host process knows it too, and tells it itself.
  tellRefused = (refused) => void (refused !== told && tell((told = refused)))
}
const forget = () => (clearTimeout(refused?.timer), (refused = undefined))
function heardCloud(status: Status) {
  if (status.kind === 'connecting') return
  forget()
  if (refusesOrg(status)) {
    refused = { at: Date.now(), timer: setTimeout(() => clients.get('cloud')?.reconnect(), HOUR) }
    tellRefused(true)
  } else if (status.kind === 'up') tellRefused(false)
}

/** Connects again after the engine came up or the computer woke. `anew`: somebody else is signed in, or another
 *  organization is open. A cloud that refuses the organization is otherwise asked once an hour. */
export function reconnectCore(anew = false) {
  if (anew) {
    forget()
    tellRefused(false)
    for (const client of clients.values()) client.forget()
  }
  for (const [server, client] of clients) if (server !== 'cloud' || !refused || Date.now() - refused.at >= HOUR) client.reconnect()
}

let skew = 0
const aheads = new Map<CoreServerName, number>()
/** The servers' clock, in ms. Ages and running times read it, so a wrong clock on this computer shows no wrong time.
 * `of`: the clock of that one, for a time that it acts on itself: when a request expires, a message goes out or a snooze
 * ends. Without it, that of the server heard last. */
export const now = (of?: CoreServerName) => Date.now() + ((of && aheads.get(of)) ?? (of === 'nexus' ? 0 : skew))

/** A new idempotency key. Keep it with the change it names, and send the change again with the same one. */
export const newKey = () => crypto.randomUUID()

export type { CoreServerName, Status }

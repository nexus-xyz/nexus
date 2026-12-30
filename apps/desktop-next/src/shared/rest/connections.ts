import { defineLater } from './api'

export interface Field {
  name: string
  label: string
  description: string
  example: string
  secret: boolean
  required: boolean
}
export interface Connector {
  id: string
  name: string
  purpose: string
  category: string
  oauth: boolean
  /** This Gateway offers it. False: in preview, and no call uses it. */
  offered: boolean
  /** Whether the person may use it. `unknown`: Gateway could not check. */
  usable: 'yes' | 'no' | 'unknown'
  /** Whose accounts it runs with: `user`, `org`. Empty: it needs none. */
  connects: string[]
  fields: Field[]
  /** What it is and does in the catalog's words, for the search. Never an account. */
  about: string
  /** The catalog's own mark: a path in a box of 24. */
  drawn?: string
}
/** One thing a connector lets agents do. */
export interface Ability {
  /** The operation's exact name, which the rules use. */
  id: string
  /** It changes something, and only one operation has this id. */
  changes: boolean
  /** Whether it only reads. `unknown`: the server did not say, or said both. */
  kind: 'read' | 'change' | 'unknown'
  /** The service's own short name for it. Most send none. */
  title: string
  /** Its description, which is written for a model. */
  full: string
}
/** One change Nexus may make in a session. */
export interface ChatWrite {
  connector: string
  operation: string
}
export interface ChatPolicy {
  enabled: boolean
  writes: ChatWrite[]
}
export interface Connection {
  connector: string
  account: string
  label: string
  scope: string
  status: 'active' | 'needs_reconnect' | 'suspended'
}
export interface Availability {
  name: string
  availability: string
  teams: string[]
  /** Nobody chose: it is Nexus's default. */
  byDefault: boolean
  offered: boolean
  /** What it can be set to. An older Gateway does not say. */
  choices?: string[]
  /** Changes with each save. An older Gateway sends none. */
  version?: string
}

/** A member's ask for a connector that is off for them. */
export interface ConnectorRequest {
  id: string
  connector: string
  /** A team's short name. Null: for the whole organization. */
  team: string | null
  requestedBy: string
  requestedAt: string
  note: string
  state: 'held' | 'approved' | 'declined'
  decidedBy: string
  decidedAt: string
}

declare module './api' {
  interface RestApi {
    'connections.catalog': { params: void; result: Connector[] }
    'connections.list': { params: void; result: Connection[] }
    /** Those who decide get everybody's, anyone else their own. */
    'connections.requests': { params: void; result: ConnectorRequest[] }
    /** Asking again for the same thing answers the request that waits. */
    'connections.ask': { params: { connector: string; team?: string; note?: string }; result: void }
    'connections.decide': { params: { id: string; approve: boolean }; result: void }
    /** The same, or a refusal when Gateway's list has a gap: what proves that an account came back. */
    'connections.verified': { params: void; result: Connection[] }
    /** `url`: approve it there. Secrets go once. */
    /** `write`: for an account that may only read so far. */
    /** `with`: other connectors of the same service that one approval is to bring. A server that cannot do that answers for
     *  the first one alone. */
    'connections.oauth': { params: { connector: string; scope?: 'org'; write?: boolean; with?: string[] }; result: { url: string } }
    'connections.abilities': { params: { connector: string }; result: Ability[] }
    'connections.connect': { params: { connector: string; fields: Record<string, string>; scope?: 'org' }; result: void }
    'connections.disconnect': { params: { connector: string; account: string; org?: boolean }; result: void }
    /** `chat`: what Nexus may change in sessions. Null when it could not be read whole. */
    'connections.rules': { params: void; result: { connectors: Availability[]; chat: ChatPolicy | null } }
    /** `base`: the rule as the person saw it. Refused when it is another one by now. */
    'connections.setRule': { params: { base: Availability; availability: string; teams: string[] }; result: void }
    /** The switch, or the whole list. `base`: as the person saw them. */
    'connections.agentWrites': { params: void; result: { enabled: boolean; waiting: boolean } | null }
    'connections.setAgentWrites': { params: { enabled: boolean }; result: void }
    'connections.setChatWrites': { params: { base: ChatPolicy; enabled?: boolean; writes?: ChatWrite[] }; result: void }
  }
}

export default defineLater<'connections'>(
  {
    'connections.catalog': true,
    'connections.list': true,
    'connections.verified': true,
    'connections.requests': true,
    'connections.ask': true,
    'connections.decide': true,
    'connections.oauth': true,
    'connections.abilities': true,
    'connections.connect': true,
    'connections.disconnect': true,
    'connections.rules': true,
    'connections.setRule': true,
    'connections.agentWrites': true,
    'connections.setAgentWrites': true,
    'connections.setChatWrites': true,
  },
  // Only the connector pages and the first steps need these.
  async () => (await import('./connections/calls')).default,
)

// The plans that the person connected, for their cloud sessions too. For Claude, `claude setup-token` makes a sign-in
// that works on another machine. The host runs it and keeps the token (src/host/plans/README.md).
// No type here holds one, and nothing that crosses to a window ever may.

/** Whether Nexus's servers keep a maker's logins now. `organization`: it allows no personal plans. `own_cloud`: they are
 *  kept, and no cloud session can run on one, because the organization has machines of its own. */
export type PlanOffer = 'on' | 'off' | 'organization' | 'own_cloud'

/** A plan account that the person connected. */
export interface PlanApproval {
  /** The server's (`pln_…`), or ours (`c_…`). */
  id: string
  /** As in a session's `agent`. */
  agent: string
  /** The engine's id of the account on this computer that it was made for. Empty: the agent's own sign-in. Undefined: made elsewhere. */
  account?: string
  email?: string
  /** "Claude Max" */
  plan?: string
  /** Where its login is. `computer`: with this app, also in a browser. `nowhere`: each cloud machine asks the person for a code. */
  kept: 'server' | 'computer' | 'nowhere'
  /** Why it runs nothing now. `ended`: the person connects it again. `off`: the server hands none out at the moment. */
  idle?: 'ended' | 'off'
}

export interface Approving {
  /** One run: a later one has another. */
  id: string
  agent: string
  /** The engine's id of the account. */
  account: string
  /** `reading`: the server takes what the person gave. */
  state: 'starting' | 'waiting' | 'reading' | 'failed'
  /** The page to approve on, for a browser that did not open. Always one of the maker's. */
  link?: string
  /** The person types it on that page. */
  code?: string
  codeEndsAt?: string
  /** Why it failed, for people. */
  why?: string
  /** Nobody came in time. */
  late?: boolean
  /** Nexus cannot run the approval on this computer. The person copies the token from a terminal, and `plans.takeCopied` takes it. */
  byCopy?: boolean
}

/** How a session's own cloud machine gets the plan, where no server keeps the login. */
export interface PlanDelivery {
  /** `code`: the person signs the agent in on the machine, with a code. `missing`: it waits for the plan, and this app has none for it. */
  state: 'waiting' | 'given' | 'code' | 'missing' | 'failed'
  agent: string
  machine?: string
  why?: string
}

export interface PlansView {
  approvals: PlanApproval[]
  /** At most one for each agent. */
  approving: Approving[]
  /** By agent. Missing: the server does not know such logins. */
  offers: Record<string, PlanOffer>
  /** The server did not answer yet, and what it said last is not known. */
  reading?: boolean
  /** The server did not say what it keeps, so `offers` is not known. */
  unread?: boolean
  /** This sign-in does not say which app it is from, so the server says nothing of the plans: the person signs in once more. */
  signInAgain?: boolean
  /** The page of Nexus on the web where the person allows this device to use the plans. Until then it uses none of them. */
  confirm?: string
  /** This app can start the person's bots on their Claude plan, while it is open. */
  bots?: boolean
  /** By session. Only what this app did since it opened. */
  machines?: Record<string, PlanDelivery>
}

export interface PlansApi {
  'plans.state': { params: void; result: PlansView }
  /** As `plans.state`, and the server is asked now. */
  'plans.readAgain': { params: void; result: PlansView }
  /** Lets a plan run cloud sessions. `plans.state` says how it goes. `renews`: its page is open already. `after`: the sign-in that this follows by itself. Each window sends it, and it begins once. */
  'plans.approve': { params: { agent: string; account: string; email?: string; plan?: string; renews?: boolean; after?: string }; result: void }
  'plans.cancel': { params: { agent: string }; result: void }
  /** The token that the person copied. The window never sees it: main reads the clipboard and gives it to the host. */
  'plans.takeCopied': { params: void; result: void }
  /** The plan `approval` pays for this new cloud session: its machine gets it once it is up. */
  'plans.runs': { params: { session: string; approval: string }; result: void }
  /** The session is open, works, or its machine came back: it gets the plan if it does not have it. */
  'plans.give': { params: { session: string; woke?: boolean }; result: void }
  /** A bot of the person waits for their plan. `chosen`: they chose the plan for one just now. */
  'plans.startBots': { params: { chosen: boolean }; result: void }
  'plans.forget': { params: { id: string }; result: void }
}

export interface PlansEvents {
  'plans.state': PlansView
}

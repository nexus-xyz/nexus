// Sign-in and the person's organization. The token never leaves the host.

export interface Account {
  gateway: string
  org: string | null
  /** Gateway answered, and named no organization. Never set while it cannot be asked. */
  noOrg?: true
  /** The person's id at Gateway, the same at every sign-in: what this device keeps is theirs by it. Absent: not known yet. */
  user?: string
  /** The organization's name in web addresses. */
  orgSlug?: string | null
  /** The web app's address, where `/app/<slug>` pages are. */
  ui?: string
  orgName: string | null
  userName: string | null
  email: string | null
}

/** With none of the three, the person signed out or was never here. At most one of them is set. */
export interface SignedOut {
  status: 'signed-out'
  /** The person goes on without an account: the app is open, for the work on this computer. */
  none?: true
  /** The sign-in stopped working: not the person's own sign-out. The app waits for a new one. */
  expired?: true
  /** The person signed out on the website: this browser keeps nothing of theirs. */
  leaves?: true
  /** Signed in on the website, and not let into this organization. */
  noAccess?: true
}
export type AuthState =
  /** `away`: the website has not said who it is, because Nexus does not answer (`down`) or holds this person back
   *  (`busy`). It asks again by itself; `until`: not before then. */
  { status: 'checking'; away?: 'down' | 'busy'; until?: number } | SignedOut | { status: 'signed-in'; account: Account }

export interface DeviceCode {
  /** What the person types there. Absent: nothing, the browser comes back by itself. */
  userCode?: string
  url: string
  /** In ms since 1970. */
  expiresAt: number
}

/** How the person signs in on the website. Their Nexus account has these. */
export type SignInWay = 'google' | 'email'

export interface AuthApi {
  /** Runs the sign-in in the browser to the end. Resolves once signed in; rejects on cancel, refusal or expiry. */
  'auth.signIn': { params: { way?: SignInWay }; result: AuthState }
  /** Signs in with a personal API key. Rejects a key that Gateway does not know, and keeps nothing of it. */
  'auth.useKey': { params: { key: string }; result: AuthState }
  'auth.cancel': { params: void; result: void }
  /** Asks who it is now, while `checking` says that Nexus is away. */
  'auth.retry': { params: void; result: void }
  'auth.signOut': { params: void; result: void }
  /** Opens the app with no account, for the work on this computer. It stays so until the person signs in. */
  'auth.continueWithout': { params: void; result: AuthState }
  /** `to`: the page of Settings that the website opens there. The installed app goes to it itself. */
  'auth.switchOrg': { params: { org: string; to?: 'billing' }; result: void }
}

export interface AuthEvents {
  'auth.state': AuthState
  /** The page that is open in the browser, and the code for it if it asks for one, while `auth.signIn` waits. */
  'auth.device': DeviceCode
}

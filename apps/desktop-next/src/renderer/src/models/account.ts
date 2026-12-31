import type { AuthState, DeviceCode, SignInWay } from '@shared/contract'
import { reconnectCore } from '@/services/core'
import { call } from '@/services/platform'
import { deviceStore, resetScope } from './scope'

// Who is signed in, and to which organization. The host process owns the token.

interface AccountState {
  auth: AuthState
  /** The code to confirm in the browser while a sign-in waits. */
  device: DeviceCode | null
  gateway?: string
}

export const useAccount = deviceStore<AccountState>(() => ({ auth: { status: 'checking' }, device: null }))

/** The scope of somebody who goes on without an account. */
export const WITHOUT = 'none'
/** Nobody is signed in, and the app waits for it. */
export const OUT = 'out'
/** Undefined: it is not known yet who it is. */
const scopeOf = (auth: AuthState) => (auth.status === 'signed-in' ? JSON.stringify([auth.account.gateway, auth.account.user ?? null, auth.account.org]) : auth.status === 'signed-out' ? (auth.none ? WITHOUT : OUT) : undefined)

/** Names the person and organization of now, for what this device keeps for them (models/kept.ts). Undefined when the
 *  person cannot be told apart from another: nothing is kept then. */
export function scopeKey(): string | undefined {
  const { auth } = useAccount.getState()
  return auth.status === 'signed-in' && !auth.account.user ? undefined : scopeOf(auth)
}

const samePersonIn = (was: AuthState, now: AuthState) => was.status === 'signed-in' && now.status === 'signed-in' && !!now.account.user && was.account.user === now.account.user && was.account.gateway === now.account.gateway

/** Another person or organization makes all scoped state new first. */
export function setAuth(auth: AuthState) {
  const { auth: was, device } = useAccount.getState()
  // A host process that started again reads the sign-in first. Until then the person is who they were.
  if (auth.status === 'checking' && was.status !== 'checking') return
  const [before, after] = [scopeOf(was), scopeOf(auth)]
  useAccount.setState({ auth, device: auth.status === 'signed-in' ? null : device })
  if (after !== undefined && before !== after) {
    resetScope(before === undefined, samePersonIn(was, auth))
    reconnectCore(true)
  }
}

export const signIn = (way?: SignInWay) => call('auth.signIn', { way })
export const signInWithKey = (key: string) => call('auth.useKey', { key })
export const cancelSignIn = () => call('auth.cancel')
export const signOut = () => call('auth.signOut')
/** Opens the app with no account, for the work on this computer. Only where `platform().has.withoutAccount`. */
export const continueWithoutAccount = () => call('auth.continueWithout')
export const switchOrg = (org: string, to?: 'billing') => call('auth.switchOrg', { org, to })

/**
 * How it stands with the person's account.
 * - `none`: they go on without one. The app is open, and what needs an account says so where it is reached for.
 * - `expired`: the sign-in ended by itself. The app waits for a new one, and shows nothing of anybody meanwhile.
 * - `out`: signed out, or never signed in.
 */
export type Standing = 'checking' | 'signed-in' | 'none' | 'expired' | 'no-access' | 'out'
export const standingOf = (auth: AuthState): Standing => (auth.status !== 'signed-out' ? auth.status : auth.none ? 'none' : auth.expired ? 'expired' : auth.noAccess ? 'no-access' : 'out')
export const useStanding = () => useAccount((s) => standingOf(s.auth))
/** The app is open and nobody is signed in. */
export const goesWithout = () => standingOf(useAccount.getState().auth) === 'none'

/** The signed-in account, or null. */
export const useSignedIn = () => useAccount((s) => (s.auth.status === 'signed-in' ? s.auth.account : null))

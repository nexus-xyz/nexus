import type { AuthApi } from '@shared/contract'
import type { Handlers } from './types'

export const authHandlers: Handlers<keyof AuthApi> = {
  'auth.signIn': async ({ way }, { auth, local }) => {
    const state = await auth.signIn(way)
    await local.start()
    return state
  },
  'auth.useKey': async ({ key }, { auth, local }) => {
    const state = await auth.useKey(key)
    await local.start()
    return state
  },
  // The host reads the sign-in from this computer: there is nothing to wait for.
  'auth.retry': () => {},
  'auth.cancel': (_params, { auth }) => auth.cancel(),
  'auth.signOut': async (_params, { auth, local, plans }) => {
    local.stop()
    await plans.signedOut()
    await auth.signOut()
    await local.start()
  },
  'auth.continueWithout': async (_params, { auth, local }) => {
    local.stop()
    const state = await auth.continueWithout()
    await local.start()
    return state
  },
  'auth.switchOrg': async ({ org }, { auth, local }) => {
    await auth.switchOrg(org)
    await local.start()
  },
}

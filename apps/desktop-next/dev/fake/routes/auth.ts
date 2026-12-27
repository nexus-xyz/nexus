import { part, Refused, type Routes } from '../routes'
import { people } from './account'

// The device sign-in: the person's yes comes after a few questions of the app.

interface SignIn {
  /** How often the app asks before the yes. */
  polls: number
  expiresIn: number
  /** This Gateway signs the app in through the browser, with no code to type. */
  browser?: boolean
  /** The person says no in the browser. */
  deny?: boolean
}

export default {
  'GET /': ({ world }) => ({ name: 'Nexus Gateway', ...(part<SignIn>(world, 'signIn', () => ({ polls: 3, expiresIn: 600 })).browser && { desktopSignIn: { authorize: '/authorize', redirectPath: '/auth/callback' } }) }),
  'POST /v1/auth/device': ({ world }) => {
    const { expiresIn } = part<SignIn>(world, 'signIn', () => ({ polls: 3, expiresIn: 600 }))
    return { device_code: 'device', user_code: 'KBDT-4821', verification_uri_complete: 'https://nexus.example/app/device?code=KBDT-4821', interval: 1, expires_in: expiresIn }
  },
  'POST /v1/auth/token': ({ world, body }) => {
    const state = part<SignIn>(world, 'signIn', () => ({ polls: 3, expiresIn: 600 }))
    const asked = body as { grant_type?: string; code?: string } | undefined
    if (asked?.grant_type === 'authorization_code') {
      if (asked.code !== 'nxa_fake') throw new Refused(400, 'invalid_grant', 'this code is unknown')
      state.polls = 0
    }
    if (state.deny) throw new Refused(400, 'access_denied', 'the login was denied')
    if (--state.polls > 0) throw new Refused(400, 'authorization_pending', 'Not yet.')
    world.signedIn = true
    const { next, of } = people(world)
    // Each sign-in has its own token: an engine keeps whose a token is.
    const count = Object.keys(of).length
    const token = `fake-token-of-the-person${count ? `-${count + 1}` : ''}`
    of[token] = next
    return { access_token: token, tenant: 'org_acme', user: { name: next.name, email: next.email } }
  },
  'POST /v1/auth/logout': ({ world }) => {
    world.signedIn = false
    return {}
  },
} satisfies Routes

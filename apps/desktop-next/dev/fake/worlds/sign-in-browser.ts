import type { World } from '../world'

/** Nobody is signed in, and this Gateway signs the app in through the browser, with no code to type. */
export default { signedIn: false, rest: { signIn: { polls: 3, expiresIn: 600, browser: true } } } satisfies World

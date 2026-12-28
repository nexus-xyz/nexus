import type { World } from '../world'

/** Signed out, and nobody confirms the code: it runs out after a while. */
export default { signedIn: false, rest: { signIn: { polls: 10_000, expiresIn: 9 } } } satisfies World

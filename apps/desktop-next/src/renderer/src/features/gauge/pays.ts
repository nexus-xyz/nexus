/** A start's or a session's `provider` as Gateway names it. Undefined: it does not say. */
export const routeOf = (provider: string | null | undefined) => (provider?.startsWith('subscription') ? 'subscription' : provider === 'nexus' ? 'gateway' : undefined)

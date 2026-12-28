// Stripe and the bank send the person back with marks in the address, and some are secrets. They leave the address before
// anything else runs, so no request, report or referrer has them: this is the first import of each entry. What is kept is
// only a hint that billing is worth reading again, never what happened to money.

export type Mark = 'done' | 'left'
const CHECKOUT: Record<string, Mark> = { done: 'done', credits: 'done', plan: 'done', cancelled: 'left', credits_cancelled: 'left', plan_cancelled: 'left' }
const SECRETS = ['payment_intent', 'payment_intent_client_secret', 'setup_intent', 'setup_intent_client_secret']

/** The mark that an address carries, and the address without it. */
export function readMarks(href: string): { mark?: Mark; clean: string } {
  const url = new URL(href)
  const query = url.searchParams
  const mark = CHECKOUT[query.get('checkout') ?? ''] ?? (query.get('confirmed') === '1' ? ('done' as const) : undefined)
  const gone = [...SECRETS, ...(mark ? ['checkout', 'confirmed', 'session_id', 'redirect_status'] : [])].filter((name) => query.has(name))
  for (const name of gone) query.delete(name)
  return { mark, clean: gone.length ? url.href : href }
}

/** For this tab, through a reload. */
const KEY = 'nexus.stripe'
const FOR_MS = 10 * 60_000

export function returnMark(now = Date.now()): { mark: Mark; at: number } | undefined {
  try {
    const kept = JSON.parse(sessionStorage.getItem(KEY) ?? 'null') as { mark: Mark; at: number } | null
    return kept && now - kept.at < FOR_MS ? kept : undefined
  } catch {
    return undefined
  }
}

export const forgetMark = () => {
  try {
    sessionStorage.removeItem(KEY)
  } catch {
    // Nothing is kept there.
  }
}

if (typeof window !== 'undefined') {
  const { mark, clean } = readMarks(location.href)
  if (clean !== location.href) history.replaceState(history.state, '', clean)
  try {
    if (mark) sessionStorage.setItem(KEY, JSON.stringify({ mark, at: Date.now() }))
  } catch {
    // The page only says less.
  }
}

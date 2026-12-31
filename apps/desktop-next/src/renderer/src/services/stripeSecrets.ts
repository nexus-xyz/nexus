// The bank sends a person back with secrets of the payment in the address. They leave it before anything else runs, so no
// request, report or referrer of the app has them: this is the first import of each entry. The rest of the address says
// what happened, and Billing reads it (features/org/stripeBack.ts).

const SECRETS = ['payment_intent', 'payment_intent_client_secret', 'setup_intent', 'setup_intent_client_secret']

export function withoutSecrets(href: string): string {
  const url = new URL(href)
  const found = SECRETS.filter((name) => url.searchParams.has(name))
  for (const name of found) url.searchParams.delete(name)
  return found.length ? url.href : href
}

if (typeof window !== 'undefined') {
  const clean = withoutSecrets(location.href)
  if (clean !== location.href) history.replaceState(history.state, '', clean)
}

import type { ActiveSecret, SecretsApi } from '@shared/contract'

// What the fake's agents hold, in a browser: two secret files in "Fix the login redirect" when the address has
// `?secrets`. With `?secrets=fail`, a Revoke fails.

const MINUTE = 60_000
const from = Date.now()
let held: (ActiveSecret & { until: number })[] = [
  { id: 'grant_github', thread: 'cs_login', name: 'GITHUB_TOKEN', ms: 0, failed: false, until: from + 14.5 * MINUTE },
  { id: 'grant_db', thread: 'cs_login', name: 'DATABASE_URL', ms: 0, failed: false, until: from + 8.5 * MINUTE },
]
const waiting = new Set<() => void>()

const read = (session: string) => {
  const wanted = new URLSearchParams(location.search).has('secrets')
  const secrets = (wanted ? held : []).filter((one) => one.thread === session).map(({ until, ...one }) => ({ ...one, ms: until - Date.now() }))
  return { secrets, seen: JSON.stringify(secrets.map((one) => one.id)) }
}

export async function activeSample({ session, seen }: SecretsApi['secrets.active']['params']) {
  while (read(session).seen === seen) await new Promise<void>((done) => waiting.add(done))
  return read(session)
}

export function revokeSample({ secrets }: SecretsApi['secrets.revoke']['params']) {
  if (new URLSearchParams(location.search).get('secrets') === 'fail') throw new Error('Nexus could not remove a secret file. Try again.')
  held = held.filter((one) => !secrets.some(({ id }) => id === one.id))
  for (const done of [...waiting]) done()
  waiting.clear()
}

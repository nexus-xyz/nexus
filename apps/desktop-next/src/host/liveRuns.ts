// How many agents run in each of the person's organizations, for the "2 running" beside it in the menus. The engine
// says it by scope (`host_status` `liveRuns`: `{"<gateway>|<org>": 2}`), and counts only the organizations it holds a
// sign-in of the person's for: another person's sign-in drops those of the one before.

const bare = (gateway: string) => gateway.replace(/\/+$/, '')

/** The counts of `gateway`'s organizations, by the organization the engine knows (its slug, else its id). Another
 *  server's, and anything the engine did not say well, are left out. */
export function runsByOrg(liveRuns: unknown, gateway: string): Record<string, number> {
  const runs: Record<string, number> = {}
  if (!liveRuns || typeof liveRuns !== 'object') return runs
  for (const [scope, count] of Object.entries(liveRuns)) {
    const at = scope.lastIndexOf('|')
    if (at < 0 || bare(scope.slice(0, at)) !== bare(gateway)) continue
    if (typeof count === 'number' && count > 0) runs[scope.slice(at + 1)] = count
  }
  return runs
}

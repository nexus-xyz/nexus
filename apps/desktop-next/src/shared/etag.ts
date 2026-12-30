// `If-Match` on an edit of an editable resource, as the desktop app does it (crates/nexus-client/src/etag.rs). Gateway refuses
// such an edit without it (428 `if_match_required`), and a stale one with 412 `version_mismatch`.

/** The edits that need `If-Match`. It mirrors Gateway's own list; each path's `GET` serves the `ETag`. */
const REQUIRED: [string, string][] = [
  ['PUT', '/v1/agent-instructions'],
  ['PUT', '/v1/agents/access'],
  ['PATCH', '/v1/chat/sessions/{id}'],
  ['DELETE', '/v1/chat/sessions/{id}'],
  ['PUT', '/v1/notifications/settings'],
  ['PUT', '/v1/orgs/settings'],
  ['PUT', '/v1/people/{userId}/budget'],
  ['PUT', '/v1/policies/agents/{agent}'],
  ['PUT', '/v1/policies/chat-writes'],
  ['PUT', '/v1/policies/organization'],
  ['PUT', '/v1/policies/review-events'],
  ['PUT', '/v1/policies/teams/{slug}'],
  ['PUT', '/v1/presence/settings'],
  ['PUT', '/v1/projects/{id}/instructions'],
  ['PUT', '/v1/theme'],
  ['PATCH', '/v1/teams/{slug}'],
  ['DELETE', '/v1/teams/{slug}'],
]

export const resourceOf = (path: string) => path.split(/[?#]/)[0]!

const fills = (pattern: string, path: string) => {
  const [want, have] = [pattern.split('/'), resourceOf(path).split('/')]
  return want.length === have.length && want.every((w, i) => (w.startsWith('{') ? !!have[i] : w === have[i]))
}

/** A list that sits where a `{slug}` would, and has no version. */
const listed = (path: string) => resourceOf(path) === '/v1/teams/pending'

export const needsIfMatch = (method: string, path: string) => !listed(path) && REQUIRED.some(([verb, pattern]) => verb === method && fills(pattern, path))
export const isEditable = (path: string) => !listed(path) && REQUIRED.some(([, pattern]) => fills(pattern, path))

/** The last `ETag` read of each editable path. Absent: never read. Null: read, and it has none. */
export class Etags {
  #known = new Map<string, string | null>()

  get(path: string): string | null | undefined {
    return this.#known.get(resourceOf(path))
  }

  /** Before a write: a write under a resource can change that resource's version. */
  touch(method: string, path: string) {
    if (method === 'GET') return
    const written = resourceOf(path)
    for (const key of this.#known.keys()) if (written.startsWith(`${key}/`)) this.#known.delete(key)
  }

  learn(method: string, path: string, status: number, etag: string | null) {
    if (!isEditable(path)) return
    const key = resourceOf(path)
    const ok = status >= 200 && status < 300
    const read = method === 'GET'
    if (status === 412 || (ok && method === 'DELETE') || (ok && !read && !etag)) this.#known.delete(key)
    else if (ok && (read || etag)) this.#known.set(key, etag)
  }
}

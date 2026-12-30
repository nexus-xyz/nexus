/** What the website's relay lets the page ask of the agent service, as the website
 * lists it. Approving a request for a login and changing what a login may be used for are not in it: the person's own
 * computer does those. `:` is one id. */
const CALLS = `
POST /agent/ask
GET /agent/conversations
GET,DELETE /agent/conversations/:
POST /agent/conversations/:/read
POST /agent/conversations/:/archive
POST /agent/conversations/:/compact
POST /agent/writes/:/approve
POST /agent/writes/:/decline
PATCH /agent/writes/:
GET /agent/context
GET,PUT /agent/model
GET,PUT /agent/runs-on
GET /agent/brief/today
GET /agent/intro
POST /agent/intro/seen
GET,DELETE /agent/memory
POST /agent/memory/notes
PATCH,DELETE /agent/memory/notes/:
PUT /agent/memory/learning
GET,PUT /agent/compaction
POST /agent/memory/import
DELETE /agent/memory/imports/:
GET,PUT /agent/approvals/settings
DELETE /agent/approvals/rules
DELETE /agent/approvals/rules/:
GET /agent/privacy
GET,PUT /agent/pause
POST /agent/revoke
GET /agent/vault
GET /agent/vault/activity
PUT /agent/vault/card
POST /agent/vault/asks/:/decline
GET,POST /agent/watches
GET,POST /agent/routines
GET,DELETE /agent/routines/:
GET,PATCH,DELETE /agent/watches/:
`
  .trim()
  .split('\n')
  .map((line) => {
    const [methods = '', path = ''] = line.split(' ')
    return { methods: methods.split(','), parts: path.split('/') }
  })

/** `path` as the browser sent it: one with an escape in it is none of the app's. */
export function inAgentList(method: string, path: string): boolean {
  const parts = path.split('/')
  return CALLS.some((call) => call.methods.includes(method) && call.parts.length === parts.length && call.parts.every((part, at) => (part === ':' ? /^(?!\.{1,2}$)[A-Za-z0-9._:-]{1,128}$/.test(parts[at]!) : part === parts[at])))
}

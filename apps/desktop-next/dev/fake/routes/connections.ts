import { GITHUB, LINEAR, NUMBERS, SIXTY, SLACK, type Tool } from '../connectorTools'
import { part, Refused, type Routes } from '../routes'
import { here } from './account'
import type { World } from '../world'

const op = (name: string, summary: string, effect: 'read' | 'mutate'): Tool => ({ name, summary, effect })
const field = (description: string, example: string, secret = false) => ({ type: 'string', description, examples: [example], ...(secret && { 'x-nexus-secret': true }) })
const connector = (name: string, displayName: string, purpose: string, category: string, extra: object) => ({ name, displayName, purpose, category, description: purpose, offered: true, usable: true as boolean | null, connects: ['user'], oauth: false, form: null as object | null, operations: [] as Tool[], ...extra })
const CATALOG = [
  connector('github', 'GitHub', 'Repositories, pull requests and issues.', 'Code', { oauth: true, connects: ['user', 'org'], operations: GITHUB }),
  connector('linear', 'Linear', 'Issues, comments and projects.', 'Work', { oauth: true, operations: LINEAR }),
  connector('jira', 'Jira', 'Issues and boards.', 'Work', { operations: SIXTY, form: { required: ['site', 'email', 'token'], properties: { site: field('Your Jira address', 'acme.atlassian.net'), email: field("The account's email", 'you@acme.com'), token: field('API token', 'ATATT…', true) } } }),
  connector('slack', 'Slack', 'Channels and messages.', 'Communication', { connects: ['org'], operations: SLACK }),
  // Its purpose is the server's line for one it has no words for, and it is not true: this one only reads.
  connector('shop-numbers', 'Shop numbers', 'Nexus can read it, and each write asks you first.', 'Work', { connects: [], operations: NUMBERS }),
  connector('figma', 'Figma', 'Files and their frames.', 'Design', { oauth: true, usable: null }),
  connector('google-drive', 'Google Drive', 'Files, folders and who can open them.', 'Files', { oauth: true, operations: [op('google_drive_file_list', 'List files', 'read'), op('google_drive_file_create', 'Write (needs a write grant): make a file', 'mutate'), op('google_drive_file_delete', 'Write (needs a write grant): move a file to the trash', 'mutate'), op('google_drive_export_file', 'Write (needs a write grant): turn a file into another format and keep the result beside it', 'mutate'), op('google_drive_folder_create', 'Write (needs a write grant): make a folder', 'mutate'), op('google_drive_comment_add', 'Write (needs a write grant): comment on a file', 'mutate')] }),
  connector('google-calendar', 'Google Calendar', 'Events and their guests.', 'Work', { oauth: true, operations: [op('events_list', 'List events', 'read')] }),
  connector('notion', 'Notion', 'Pages and databases.', 'Files', { oauth: true, offered: false }),
  connector('sentry', 'Sentry', 'Errors and the releases they came with.', 'Code', { oauth: true, connects: ['user', 'org'], operations: [op('issues_read', 'Read errors', 'read')] }),
  connector('stripe', 'Stripe', 'Payments and customers.', 'Money', { usable: false, connects: ['org'] }),
]
export const accounts = () => [{ connector: 'linear', account: 'a1', identity: 'sam@example.com', scope: 'user', status: 'active' }, { connector: 'github', account: 'mine', identity: 'sam-dev', scope: 'user', status: 'active' }, { connector: 'github', account: 'o1', identity: 'acme-bot', scope: 'org', status: 'active' }]
/** Who the browser is signed in as at the service, so which account an approval brings. */
export const browser = () => ({ account: 'mine', identity: 'sam-dev' })
/** What a save takes, by the same rule as the PUT below. */
const choices = ({ connects, offered }: { connects: string[]; offered: boolean }) => ['disabled', ...(offered && (!connects.length || connects.includes('user')) ? ['available'] : []), ...(offered && (!connects.length || connects.includes('org')) ? ['enabled_for_all'] : [])]
const rules = () => CATALOG.map((c) => ({ name: c.name, availability: c.name === 'stripe' ? 'disabled' : c.connects.includes('user') ? 'available' : 'enabled_for_all', teams: [] as string[], default: true, offered: c.offered, choices: choices(c), version: '1' }))
const agentWrites = () => ({ enabled: true })
const writes = () => ({ enabled: false, default: true, operations: [] as { connector: string; operation: string }[] })
/** The accounts that Nexus works with, as the agent service tells them: three lists of the tools' own words, without a name. */
export function agentAccounts(world: World) {
  const held = world.rest?.agentAccounts as { connector: string; account: string; scope: string; error?: string }[] | undefined
  if (!held)
    return [
      { connector: 'gmail', account: 'sam@example.com', scope: 'user', reads: ["Search your mail with Gmail's search syntax (`from:`, `newer_than:7d`), 50 a page, and the next page.", 'One message with its headers, its text and the names of its attachments.', 'The labels of the mailbox.', 'One attachment, 10 MB at most, as base64.'], writes: ['Write (needs a write grant): send an email from the connected account, or a reply in a thread.', 'Write (needs a write grant): archive a thread.'], never: ['Write (needs a write grant): delete a message. It cannot be undone.'] },
      { connector: 'google-calendar', account: 'sam@example.com', scope: 'user', reads: ['Events between two times, with their guests and answers.'], writes: ['Write (needs a write grant): a new event, with its guests.'], never: [] },
      // A personal account has nobody to share one with it.
      ...((world.rest?.org as { id?: string } | undefined)?.id === 'org_sam' ? [] : [{ connector: 'github', account: 'acme-bot', scope: 'org', ...linesOf(world, 'github') }]),
    ]
  return held.map((one) => (one.error ? { ...one, reads: [], writes: [], never: [] } : { ...one, ...linesOf(world, one.connector) }))
}
function linesOf(world: World, connector: string) {
  const { enabled, operations } = part(world, 'chatWrites', writes)
  const may = (tool: Tool) => enabled && operations.some((one) => one.connector === connector && one.operation === tool.name)
  const tools: Tool[] = known(connector).operations
  const words = (list: Tool[]) => list.map((tool) => tool.summary)
  const rest = tools.filter((tool) => tool.effect !== 'read')
  return { reads: words(tools.filter((tool) => tool.effect === 'read')), writes: words(rest.filter(may)), never: words(rest.filter((tool) => !may(tool))) }
}
const TEAMS = ['platform', 'core']
const known = (name: string) => {
  const found = CATALOG.find((c) => c.name === name)
  if (!found) throw new Refused(404, 'not_found', `no connector ${name}`)
  return found
}
/** The list names each operation; only a connector's own page says what it changes. */
const listed = ({ operations, ...c }: (typeof CATALOG)[number]) => ({ ...c, operations: operations.map(({ name, summary }) => ({ name, summary })) })
const invalid = (message: string) => new Refused(400, 'invalid_availability', message)

const needScope = (body: unknown) => {
  if (!['user', 'org'].includes((body as { scope?: string } | undefined)?.scope ?? '')) throw new Refused(400, 'invalid_request', 'Say whose account this is: scope is user or org.')
}

const requests = () => [
  { id: 'cnr_1', connector: 'stripe', team: 'core' as string | null, requestedBy: 'u_kim', requestedAt: '2026-12-22T14:00:00Z', note: 'To answer refund questions from customers.' as string | null, state: 'held', decidedBy: null as string | null, decidedAt: null as string | null },
  { id: 'cnr_0', connector: 'notion', team: null as string | null, requestedBy: 'u_kim', requestedAt: '2026-12-10T09:00:00Z', note: null as string | null, state: 'declined', decidedBy: 'u_ana' as string | null, decidedAt: '2026-12-11T10:00:00Z' as string | null },
]
/** The fake person is a member in this organization only, and a member reads and asks. */
const isMember = (world: World) => here(world).id === 'org_beta'
function decide(world: World, id: string, state: 'approved' | 'declined') {
  if (isMember(world)) throw new Refused(403, 'forbidden', 'Only an admin decides.')
  const one = part(world, 'connectorRequests', requests).find((r) => r.id === id)
  if (!one) throw new Refused(404, 'connector_request_not_found', `no connector request ${id}`)
  if (one.state !== 'held') throw new Refused(409, 'connector_request_decided', `the request is already ${one.state}`)
  return Object.assign(one, { state, decidedBy: 'u_sam', decidedAt: new Date().toISOString() })
}

export default {
  'GET /v1/connector-requests': ({ world }) => {
    const all = part(world, 'connectorRequests', requests).filter((one) => !isMember(world) || one.requestedBy === 'u_sam')
    return { requests: all, held: all.filter((one) => one.state === 'held').length }
  },
  'POST /v1/connector-requests': ({ world, body }) => {
    const { connector, team = null, note = null } = body as { connector: string; team?: string; note?: string }
    known(connector)
    const all = part(world, 'connectorRequests', requests)
    const waiting = all.find((one) => one.connector === connector && one.requestedBy === 'u_sam' && one.team === team && one.state === 'held')
    if (waiting) return { request: waiting, created: false }
    const made = { id: `cnr_${all.length + 1}`, connector, team, requestedBy: 'u_sam', requestedAt: new Date().toISOString(), note, state: 'held', decidedBy: null, decidedAt: null }
    all.unshift(made)
    return { request: made, created: true }
  },
  'POST /v1/connector-requests/:id/approve': ({ world, params }) => ({ request: decide(world, params.id!, 'approved') }),
  'POST /v1/connector-requests/:id/decline': ({ world, params }) => decide(world, params.id!, 'declined'),
  'GET /v1/connectors': ({ world }) => ({ connectors: ((world.rest?.connectors as typeof CATALOG | undefined) ?? CATALOG).map(listed) }),
  'GET /v1/connectors/:name': ({ params }) => known(params.name!),
  'GET /v1/connections': ({ world }) => ({ connections: part(world, 'connections', accounts) }),
  'POST /v1/connections/:name/oauth': ({ world, params, body }) => {
    needScope(body)
    const { scope } = body as { scope: string }
    const all = part(world, 'connections', accounts)
    const names = [params.name!, ...((body as { with?: string[] }).with ?? [])]
    if (names.length > 1 && (scope !== 'user' || names.some((name) => !name.startsWith('g')))) throw new Refused(400, 'invalid_request', 'these connectors do not share one approval: connect each by itself')
    if (names.length > 1 && world.rest?.oneApproval === false) throw new Refused(400, 'invalid_request', 'an OAuth connection takes only scope, not with')
    if (world.approves)
      setTimeout(() => {
        for (const connector of names) {
          const who = (world.rest?.approvedAs as Record<string, ReturnType<typeof browser>> | undefined)?.[connector] ?? part(world, 'browser', browser)
          const old = all.find((one) => one.connector === connector && one.scope === scope && one.account === who.account)
          if (old) old.status = 'active'
          else all.push({ connector, ...who, scope, status: 'active' })
        }
      }, world.approves)
    return { authorizeUrl: `https://auth.example/${params.name}` }
  },
  'POST /v1/connections/:name': ({ world, params, body }) => {
    needScope(body)
    const fields = body as Record<string, string>
    if (fields.token === 'wrong') throw new Refused(422, 'bad_credentials', 'Jira refused this token.')
    part(world, 'connections', accounts).push({ connector: params.name!, account: `a${Date.now()}`, identity: fields.email ?? params.name!, scope: fields.scope!, status: 'active' })
  },
  'DELETE /v1/connections/:name/:account': ({ world, params }) => {
    const all = part(world, 'connections', accounts)
    all.splice(all.findIndex((c) => c.account === params.account), 1)
  },
  'GET /v1/policies/connectors': ({ world }) => ({ connectors: part(world, 'connectorRules', rules) }),
  'PUT /v1/policies/connectors/:name': ({ world, params, body, headers }) => {
    const { connects } = known(params.name!)
    const { availability, teams, ...other } = body as { availability?: string; teams?: string[] }
    if (Object.keys(other).length || !['disabled', 'available', 'enabled_for_all'].includes(availability ?? '')) throw invalid('the body is { "availability": "disabled" | "available" | "enabled_for_all", "teams"?: [team slugs] }')
    if (availability === 'available' && connects.length && !connects.includes('user')) throw invalid('only the organization connects this connector, so no member can opt in: use enabled_for_all')
    if (availability === 'enabled_for_all' && connects.length && !connects.includes('org')) throw invalid('each member connects their own account to this connector, so it is never lent: use available')
    if (teams && !teams.length) throw invalid('teams lists at least one team; leave it out for the whole organization')
    const missing = teams?.find((team) => !TEAMS.includes(team))
    if (missing) throw invalid(`no team ${missing} in this organization`)
    const rule = part(world, 'connectorRules', rules).find((r) => r.name === params.name)!
    const next = (change: object) => Object.assign(rule, { default: false, version: `${Number(rule.version) + 1}` }, change)
    // Somebody else who saves in the same moment, once.
    const teammate = world.rest?.meanwhile as { connector: string; change: object } | undefined
    if (teammate?.connector === params.name) {
      delete world.rest!.meanwhile
      next(teammate!.change)
    }
    const match = headers['if-match']
    if (match && match !== `"${rule.version}"`) throw new Refused(412, 'version_mismatch', 'This was changed since you read it.')
    return next({ availability, teams: teams ?? [] })
  },
  /** The person's own switch, on until they turn it off. */
  'GET /v1/policies/agent-writes': ({ world }) => part(world, 'agentWrites', agentWrites),
  'PUT /v1/policies/agent-writes': ({ world, body }) => {
    const { enabled, ...other } = body as { enabled?: unknown }
    if (Object.keys(other).length || typeof enabled !== 'boolean') throw new Refused(400, 'invalid_request', 'The body is { "enabled": boolean }.')
    return Object.assign(part(world, 'agentWrites', agentWrites), { enabled })
  },
  'GET /v1/policies/chat-writes': ({ world }) => part(world, 'chatWrites', writes),
  'PUT /v1/policies/chat-writes': ({ world, body }) => {
    const { enabled, operations, ...other } = body as { enabled?: unknown; operations?: { connector: string; operation: string }[] }
    if (Object.keys(other).length || typeof enabled !== 'boolean') throw new Refused(400, 'invalid_request', 'The body is { "enabled": boolean, "operations"?: [{ "connector", "operation" }] }.')
    const kept = part(world, 'chatWrites', writes).operations
    const unknown = operations?.find((o) => !kept.some((k) => k.connector === o.connector && k.operation === o.operation) && !known(o.connector).operations.some((op) => op.name === o.operation && op.effect === 'mutate'))
    if (unknown) throw new Refused(400, 'invalid_request', `${unknown.operation} is not a change of ${unknown.connector}.`)
    Object.assign(part(world, 'chatWrites', writes), { enabled, default: false, ...(operations && { operations }) })
    return part(world, 'chatWrites', writes)
  },
} satisfies Routes

import { Refused, type Routes } from '../routes'

const TYPES = ['chats', 'artifacts', 'people', 'teams', 'models']
/** What this Gateway has to find beyond the sessions a device already lists. */
const KNOWN = [
  { type: 'artifacts', group: 'Artifacts', entity: 'artifact', id: 'art_launch', title: 'Launch checklist', subtitle: 'Doc' },
  { type: 'people', group: 'People', entity: 'member', id: 'usr_ana', title: 'Ana Souza', subtitle: 'ana@acme.test' },
  { type: 'teams', group: 'Teams', entity: 'team', id: 'team_platform', title: 'Platform', subtitle: '4 members' },
  { type: 'models', group: 'Models', entity: 'model', id: 'claude-sonnet', title: 'Claude Sonnet', subtitle: 'Anthropic' },
]

export default {
  'GET /v1/search': ({ query, world }) => {
    const q = (query.get('q') ?? '').trim().toLowerCase()
    const types = (query.get('types') ?? '').split(',')
    const limit = Number(query.get('limit'))
    if (!q) throw new Refused(400, 'invalid_request', 'Say what to search for.')
    if (types.some((type) => !TYPES.includes(type))) throw new Refused(400, 'invalid_request', 'Unknown type.')
    if (!Number.isInteger(limit) || limit < 1 || limit > 20) throw new Refused(400, 'invalid_request', 'The limit is 1 to 20.')
    const found = KNOWN.filter((one) => types.includes(one.type) && `${one.title} ${one.subtitle}`.toLowerCase().includes(q))
    // Sessions with no project, by what is said in them. Those of a project are not searched.
    const said = !types.includes('chats') ? [] : (world.cloud?.sessions ?? []).filter(({ row }) => !row.project).flatMap(({ row, events = [] }) => {
      const at = events.findLastIndex((event) => (event.kind === 'user' || event.kind === 'text') && String(event.text).toLowerCase().includes(q))
      if (at < 0) return []
      const whole = String(events[at]!.text).replace(/\s+/g, ' ')
      const from = Math.max(0, whole.toLowerCase().indexOf(q) - 24)
      const text = `${from ? '…' : ''}${whole.slice(from, from + 90)}${whole.length > from + 90 ? '…' : ''}`
      return [{ id: row.id, entity: 'session', title: row.title, subtitle: 'Chat · 600 messages', messageId: `msg_${at}`, snippet: { text, matches: [] } }]
    })
    return { groups: [...(said.length ? [{ label: 'Sessions', results: said }] : []), ...found.map(({ type, group, ...hit }) => ({ label: group, results: [hit] }))] }
  },
} satisfies Routes

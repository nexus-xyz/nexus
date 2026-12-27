import { part, Refused, type Routes } from '../routes'

// Teammates' sessions as `/v1/threads` lists them: no titles, which are sealed with the team key.
const THREADS = [
  { threadId: 'th_ana_1', personId: 'u_ana', agent: 'claude', status: 'running' },
  { threadId: 'th_ana_2', personId: 'u_ana', agent: 'codex', status: 'idle' },
  { threadId: 'th_kit_1', personId: 'u_kit', agent: 'claude', status: 'idle' },
]
type World = Parameters<Routes[string]>[0]['world']
const followed = (world: World) => part(world, 'following', () => new Set<string>(['th_ana_1']))

const change = (on: boolean): Routes[string] => ({ world, params }) => {
  const thread = THREADS.find(({ threadId }) => threadId === params.id)
  if (!thread) throw new Refused(404, 'not_found', 'No such session.')
  followed(world)[on ? 'add' : 'delete'](thread.threadId)
  return thread
}

export default {
  'GET /v1/threads': ({ world, query }) => {
    const scope = query.get('scope')
    if (scope !== 'team' && scope !== 'following') throw new Refused(400, 'bad_request', 'scope is team or following.')
    const person = query.get('person')
    return { threads: THREADS.filter((thread) => (scope === 'following' ? followed(world).has(thread.threadId) : !person || thread.personId === person)) }
  },
  'PUT /v1/threads/:id/follow': change(true),
  'DELETE /v1/threads/:id/follow': change(false),
} satisfies Routes

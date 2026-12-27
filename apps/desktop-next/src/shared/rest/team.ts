import { defineRest } from './api'

// Who in the organization is here (GPUI's team_presence.rs). The protocol has no word for it.

export interface Teammate {
  id: string
  name?: string
  email?: string
  online: boolean
  activity?: { kind: string; count?: number; title?: string | null }
}

/** A teammate's session as the list tells of it. Its title and conversation are sealed with the team key. */
export interface TeamSession {
  id: string
  person: string
  agent?: string
  status?: string
}

declare module './api' {
  interface RestApi {
    'team.presence': { params: void; result: { members: Teammate[]; showOnline: boolean } }
    /** This person's heartbeat: they are here, and what they do. */
    'team.beat': { params: { activity: 'chatting' | 'idle' }; result: void }
    /** Whether the organization's members watch each other's sessions. */
    'team.watching': { params: void; result: boolean }
    /** The team's sessions, or one teammate's, newest first. */
    'team.sessions': { params: { person?: string }; result: TeamSession[] }
    /** The ones this person follows. */
    'team.following': { params: void; result: TeamSession[] }
    'team.follow': { params: { id: string; on: boolean }; result: void }
  }
}

type Row = { userId: string; name?: string | null; email?: string | null; online?: boolean; activity?: Teammate['activity'] | null }

type Thread = { threadId: string; personId: string; agent?: string | null; status?: string | null }
const sessions = ({ threads }: { threads: Thread[] }) => threads.map(({ threadId, personId, agent, status }) => ({ id: threadId, person: personId, agent: agent ?? undefined, status: status ?? undefined }))

export default defineRest<'team'>({
  'team.presence': async (_params, rest) => {
    const answer = await rest.get<{ members?: Row[]; showOnline?: boolean }>('/v1/presence')
    const members = (answer.members ?? []).map(({ userId, name, email, online, activity }) => ({ id: userId, name: name ?? undefined, email: email ?? undefined, online: online === true, activity: activity ?? undefined }))
    return { members, showOnline: answer.showOnline === true }
  },
  'team.beat': async ({ activity }, rest) => void (await rest.post('/v1/presence', { activity: { kind: activity } })),
  'team.watching': async (_params, rest) => (await rest.shared<{ multiplayerSessions?: boolean | null }>('/v1/orgs/settings')).multiplayerSessions === true,
  'team.sessions': async ({ person }, rest) => sessions(await rest.get(`/v1/threads?scope=team&limit=50${person ? `&person=${encodeURIComponent(person)}` : ''}`)),
  'team.following': async (_params, rest) => sessions(await rest.get('/v1/threads?scope=following&limit=20')),
  'team.follow': async ({ id, on }, rest) => {
    const path = `/v1/threads/${encodeURIComponent(id)}/follow`
    await (on ? rest.put(path, {}) : rest.delete(path))
  },
})

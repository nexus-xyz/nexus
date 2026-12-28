import type { World } from '../world'
import base from './default'

// People who were put into teams before they joined: one is invited already, two are not.

const pending = (id: string, team: string, email: string, role = 'member', home = true) => ({ id, teamId: `team_${team}`, team, email, role, home, createdAt: '2026-12-20T00:00:00Z' })

export default {
  ...base,
  rest: { teamsPending: [pending('p_1', 'platform', 'new@example.com'), pending('p_2', 'core', 'new@example.com', 'lead', false), pending('p_3', 'core', 'mia@bounces.example'), pending('p_4', 'platform', 'jo@example.com')] },
} satisfies World

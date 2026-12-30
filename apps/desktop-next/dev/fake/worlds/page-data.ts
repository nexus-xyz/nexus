import type { World } from '../world'
import calls, { signups } from './page-calls'

// A page whose data an agent just proposed: its owner has to approve one query, and one failed at its last refresh.

export default {
  ...calls,
  rest: {
    ...calls.rest,
    'queries:pag_pulse': [
      { ...signups, status: 'pending', lastReadAt: undefined, lastRowCount: undefined },
      { ...signups, name: 'teams', params: [], refreshSeconds: 86_400, connector: 'snowflake', account: 'ACME-EU1', statement: 'select team, count(*) as people\nfrom people\ngroup by team', reason: 'The names of the teams, for the filter.', lastRowCount: 14, lastError: { code: 'page_query_timeout', message: 'The database took longer than 30 seconds.' } },
    ],
  },
} satisfies World

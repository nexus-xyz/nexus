import { START } from '../data'
import { PULSE } from '../pulse'
import type { FakeQuery } from '../routes/pageCalls'
import type { World } from '../world'
import base from './default'

// A page with code that keeps things, asks a model and reads rows, and the same as a colleague's.

const at = (hours: number) => new Date(START - hours * 3_600_000).toISOString()
export const signups: FakeQuery = {
  name: 'signups',
  params: [{ name: 'since', type: 'date', default: '2026-11-01' }],
  refreshSeconds: 3600,
  status: 'approved',
  connector: 'postgres',
  account: 'warehouse (read only)',
  statement: "select to_char(week, 'FMDD Mon') as week, count(*) as signups\nfrom signups\nwhere week >= :since\ngroup by week\norder by week",
  reason: 'The bars of the page: how many people signed up in each week.',
  lastReadAt: at(0.4),
  lastRowCount: 6,
}

export default {
  ...base,
  rest: {
    pages: [{ id: 'pag_pulse', title: 'Sign-ups', format: 'html', latestVersion: 1, updatedAt: at(2) }],
    'text:pag_pulse': { versions: { 1: PULSE } },
    'text:pag_theirs': { versions: { 2: PULSE } },
    'queries:pag_pulse': [signups],
    'queries:pag_theirs': [signups],
    sharedByMe: [],
    sharedWithMe: [{ id: 'art_p', kind: 'page', pageId: 'pag_theirs', pageFormat: 'html', title: 'Sign-ups of Ana', author: { name: 'Ana Lima', email: 'ana@example.com' }, mine: false, external: false, status: 'active', audience: { kind: 'org' }, createdAt: at(3), pageRole: 'view' }],
  },
} satisfies World

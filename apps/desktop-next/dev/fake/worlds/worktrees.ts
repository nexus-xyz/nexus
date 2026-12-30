import type { SessionDetails } from '../../../src/shared/nexus-kit/protocol/types'
import { session, text, turn } from '../data'
import { start, type World } from '../world'

// Sessions that left their worktrees on the computer: archived, long idle, in use, at work, and one with work to lose. Three
// came over from the installed app: an engine that knows a borrowed folder works in it, an older one only shows it, and
// one folder that app has removed since.

const DAY = 24 * 60
const one = (id: string, title: string, days: number, row: object = {}, more: Partial<SessionDetails> = {}) =>
  session(
    id,
    title,
    { project: 'pr_app', minutes: days * DAY + 5, details: { status: 'idle', provider: 'subscription:claude:own', costUsd: 0.1, worktree: { branch: `nexus/${id.slice(3).replaceAll('_', '-')}`, base: 'origin/main' }, ...more }, ...row },
    turn(title, text('Done.')),
  )

export default {
  local: {
    projects: [
      { id: 'pr_app', name: 'website', org: 'org_acme' },
      { id: 'pr_api', name: 'api', org: 'org_acme' },
    ],
    start: start(['pr_app', 'pr_api']),
    sessions: [
      one('cs_login_redirect', 'Fix the login redirect', 0),
      one('cs_rate_limits', 'Limits for each route', 0, { busy: true }, { status: 'running' }),
      one('cs_pricing_table', 'Old pricing table', 31),
      one('cs_api_errors', 'Clearer API errors', 6, { project: 'pr_api', archived: true }),
      one('cs_menu_try', 'Try a new menu, uncommitted', 19),
      one('cs_borrowed', 'Round the corners', 2, {}, { worktree: { branch: 'nexus/corners', base: 'origin/main', borrowed: true } }),
      one('cs_folder_gone', 'Warmer colors', 4, {}, { worktree: { branch: 'nexus/colors', base: 'origin/main', borrowed: true, removed: true } }),
      one('cs_folder_there', 'Shorter page titles', 3, {}, { worktree: { branch: 'nexus/titles', base: 'origin/main', removed: true } }),
      one('cs_plain', 'Works in the project folder', 40, {}, { worktree: null }),
    ],
  },
} satisfies World

import { session, text, tool, turn } from '../data'
import { start, type World } from '../world'
import { emptyChats } from './ask'

// A session that made two pages of the Library: a dashboard at its fourth version, and a board.

const page = (name: string, id: string, title: string, version: number) => tool(name, { title }, JSON.stringify({ page: { id, title }, version: { version } }))

export default {
  cloud: { orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }], start: start([]), sessions: emptyChats() },
  local: {
    projects: [{ id: 'pr_web', name: 'website', org: 'org_acme' }],
    start: start(['pr_web']),
    sessions: [
      session('cs_pages', 'Show the November spend', { project: 'pr_web', minutes: 3 }, [
        ...turn('Draw how a new person starts, as a board.', page('mcp__nexus__createPage', 'pag_board', 'Onboarding flow', 1), text('The board has one screen, with the three steps.')),
        ...turn('Put the costs of each team in a sheet.', page('mcp__nexus__createPage', 'pag_sheet', 'Team costs', 1), text('The sheet has one row for each team, and the total.')),
        ...turn('Make a dashboard of the November spend.', page('mcp__nexus__createPage', 'pag_art_3', 'Spend dashboard', 1), text('The dashboard shows the spend by week.')),
        ...turn('Mark the highest week.', page('mcp__nexus__writePageVersion', 'pag_art_3', 'Spend dashboard', 4), text('The highest week is blue now.')),
      ]),
      session('cs_plain', 'Fix the login redirect', { project: 'pr_web', minutes: 20 }, turn('Why does it fail?', text('The address is cut at the first `&`.'))),
    ],
  },
} satisfies World

import { CLOUD, type FakeSession, running, session, text, turn } from '../data'
import { cloudStart, start, type World } from '../world'
import bots from './bots'
import { board } from './channels'
import long from './long'

// The account of a person who has worked with this for months, on a slow line: 60 projects, 800 sessions on this computer
// and in the cloud, bots, channels, a few agents at work. For what a start and a switch cost (dev/start.ts).

const LOCAL = Array.from({ length: 45 }, (_, i) => `pr_l${i}`)
const FAR = Array.from({ length: 15 }, (_, i) => `pr_c${i}`)
/** Most sessions are in a few projects. */
const of = (projects: string[], i: number) => projects[i % 3 === 0 ? i % projects.length : (i * i) % 7]!
const some = (count: number, projects: string[], cloud: boolean): FakeSession[] =>
  Array.from({ length: count }, (_, i) =>
    session(
      `cs_${cloud ? 'c' : 'l'}${i}`,
      `${['Fix the', 'Look at the', 'Write tests for the', 'Clean up the'][i % 4]} ${['login redirect', 'release notes', 'slow query', 'upload form', 'cache'][i % 5]} ${i + 1}`,
      { project: of(projects, i), minutes: 3 + i * 11, ...(cloud && { where: CLOUD }), ...(i % 6 === 3 && { archived: true }), listing: { pinned: i % 90 === 1, settled: i % 7 === 4 } },
      i % 60 === 7 ? running('Go on', text('I am at it.')) : turn('Hello', text('Hi.')),
    ),
  )

export default {
  ...bots,
  restDelay: 600,
  cloud: {
    orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }],
    projects: FAR.map((id, i) => ({ id, name: `service-${i + 1}`, org: 'org_acme' })),
    sessions: some(300, FAR, true),
    start: cloudStart(FAR),
  },
  local: {
    projects: [...long.local.projects, ...LOCAL.map((id, i) => ({ id, name: `project-${i + 1}`, org: 'org_acme' }))],
    start: start(['pr_app', ...LOCAL]),
    sessions: [long.local.sessions[0]!, ...some(500, LOCAL, false)],
  },
  rest: { ...bots.rest, board },
} satisfies World

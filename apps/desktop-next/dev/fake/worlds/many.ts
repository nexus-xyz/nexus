import { session, text, turn } from '../data'
import { start, type World } from '../world'

// 2,000 sessions in 20 projects, for the sidebar. A fifth are done, and a fifth archived. A few wait or run.

const PROJECTS = Array.from({ length: 20 }, (_, i) => `pr_${i}`)

export default {
  cloud: { orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }] },
  local: {
    projects: PROJECTS.map((id, i) => ({ id, name: `project-${i + 1}`, org: 'org_acme' })),
    start: start(PROJECTS),
    sessions: Array.from({ length: 2000 }, (_, i) =>
      session(
        `cs_${i}`,
        `Piece of work ${i + 1}`,
        // Half of them are in the first project.
        { project: PROJECTS[i % 2 ? 0 : (i / 2) % PROJECTS.length]!, minutes: 5 + i * 7, ...(i % 5 === 3 && { archived: true }), listing: { pinned: false, settled: i % 5 === 4 } },
        turn('Hello', text('Hi.')),
      ),
    ),
  },
} satisfies World

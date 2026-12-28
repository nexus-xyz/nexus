import { CLOUD, session, text, turn } from '../data'
import { start, type World } from '../world'

// Cloud sessions with no parent on branches of their own, on a server that lists `mergeBack`.

const cloud = (id: string, title: string) =>
  session(id, title, { project: 'pr_web', minutes: 5, where: CLOUD, details: { status: 'idle', provider: 'credits', costUsd: 0.42 } }, turn(title, text('Done, in two commits.')), { workspace: { files: { 'src/tea.ts': { text: 'export const tea = 1\n' } } } })

export default {
  branches: {
    cs_ready: { branch: 'nexus/steep-timer', base: 'main', ahead: 2 },
    cs_older: { branch: 'nexus/new-kettle', base: 'main', ahead: 1, older: true },
  },
  cloud: {
    orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }],
    projects: [{ id: 'pr_web', name: 'website', org: 'org_acme' }],
    start: start([]),
    sessions: [cloud('cs_ready', 'Add a steep timer'), cloud('cs_older', 'Swap the kettle')],
  },
  local: { start: start([]) },
} satisfies World

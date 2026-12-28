import { CLOUD, session, text, turn } from '../data'
import { start, type World } from '../world'

// Two cloud sessions: the machine of the first is older than its server, the other's isn't.

const cloud = (id: string, title: string) => session(id, title, { project: 'pr_web', minutes: 5, where: CLOUD, details: { status: 'idle', provider: 'credits', costUsd: 0.42 } }, turn(title, text('Done. The redirect keeps where the person came from.')))

export default {
  olderMachines: ['cs_old'],
  cloud: {
    orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }],
    projects: [{ id: 'pr_web', name: 'website', org: 'org_acme' }],
    start: start([]),
    sessions: [cloud('cs_old', 'Fix the login redirect'), cloud('cs_new', 'Retry the upload')],
  },
  local: { start: start([]) },
} satisfies World

import { session, text, turn } from '../data'
import { start, type World } from '../world'

/** One project, and no agent at work. */
export default {
  cloud: { orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }] },
  local: {
    projects: [{ id: 'pr_app', name: 'website', org: 'org_acme' }],
    start: start(['pr_app']),
    sessions: [session('cs_done', 'Make the images smaller', { project: 'pr_app', minutes: 60 }, turn('The hero image is 4 MB', text('It is 180 KB now.')))],
  },
} satisfies World

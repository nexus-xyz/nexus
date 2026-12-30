import { session, text, turn } from '../data'
import { start, type World } from '../world'

const files = Object.fromEntries(Array.from({ length: 150 }, (_, index) => [`file-${String(index).padStart(3, '0')}.ts`, { text: `export const index = ${index}\n` }]))

export default {
  cloud: { orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }], start: start([]) },
  local: {
    projects: [{ id: 'pr_app', name: 'website', org: 'org_acme' }],
    start: start(['pr_app']),
    sessions: [session('cs_files', 'Check the exports', { project: 'pr_app', minutes: 5 }, turn('Check each export', text('Done.')), { workspace: { files } })],
  },
} satisfies World

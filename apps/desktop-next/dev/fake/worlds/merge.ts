import { running, session, text, tool, turn } from '../data'
import { start, type World } from '../world'

// Sessions with no parent on branches of their own, in a repository with no remote: what `Merge into main` meets.

const committed = { workspace: { files: { 'src/tea.ts': { text: 'export const tea = 1\n' } } } }
const left = { workspace: { files: { 'src/tea.ts': { text: 'export const tea = 2\n', git: 'untracked' as const } } } }
const own = (name: string, conflicts?: string[]) => ({ branch: `nexus/${name}`, base: 'main', ahead: 2, conflicts })

export default {
  branches: {
    cs_ready: own('steep-timer'),
    cs_conflict: own('new-kettle', ['src/kettle.ts', 'src/menu/list-of-every-tea-we-have-ever-sold.ts']),
    cs_left: own('loose-leaves'),
    cs_works: own('sugar'),
  },
  cloud: { orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }], start: start([]) },
  local: {
    projects: [{ id: 'pr_app', name: 'teahouse', org: 'org_acme' }],
    start: start(['pr_app']),
    sessions: [
      session('cs_ready', 'Add a steep timer', { project: 'pr_app', minutes: 6 }, turn('Add a timer', text('Done, in two commits.')), committed),
      session('cs_conflict', 'Swap the kettle', { project: 'pr_app', minutes: 9 }, turn('Swap it', text('Done.')), committed),
      session('cs_left', 'Sort the leaves', { project: 'pr_app', minutes: 12 }, turn('Sort them', text('Sorted.')), left),
      session('cs_works', 'Less sugar', { project: 'pr_app', minutes: 1 }, running('Less sugar', tool('Bash', { command: 'npm test' })), committed),
    ],
  },
} satisfies World

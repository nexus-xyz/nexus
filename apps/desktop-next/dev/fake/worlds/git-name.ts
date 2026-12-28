import { session, text, turn } from '../data'
import { start, type World } from '../world'

// A new computer: git has no name for a commit. One session with changes, and one whose folder has no git yet.

export default {
  remotes: { cs_first: { upstream: { ahead: 0, behind: 0 }, base: 'main', pulls: [], nameless: true }, cs_open: { base: 'release', pulls: [], nameless: true } },
  local: {
    projects: [{ id: 'pr_web', name: 'website' }],
    start: start([]),
    sessions: [
      session('cs_first', 'Add opening hours', { project: 'pr_web', minutes: 5 }, turn('Add opening hours', text('Added.')), { workspace: { files: { 'src/hours.ts': { text: 'export const hours = "9 to 5"\n', git: 'untracked' } } } }),
      session('cs_open', 'Add a map', { project: 'pr_web', minutes: 9 }, turn('Add a map', text('Added.')), { workspace: { files: { 'src/map.ts': { text: 'export const map = true\n', git: 'untracked' } } } }),
      session('cs_folder', 'Sketch a page', { project: 'pr_web', minutes: 20 }, turn('Sketch it', text('Here.')), { workspace: { repository: false, files: { 'index.html': { text: '<h1>Hi</h1>\n' } } } }),
    ],
  },
} satisfies World

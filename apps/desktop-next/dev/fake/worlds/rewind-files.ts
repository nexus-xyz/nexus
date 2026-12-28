import { session, text, tool, turn } from '../data'
import type { World } from '../world'
import usual from './default'

// A session whose second message changed files: going back can restore them. One was changed by hand since, and one new
// file is not certain to be the agent's.
const colors = session(
  'cs_colors',
  'Pick calmer colors',
  { project: 'pr_app', minutes: 3 },
  [
    ...turn('Which colors does the page use?', text('Two blues and a red, all in `src/styles/tokens.css`.')),
    ...turn('Make them calmer', tool('Edit', { file_path: 'src/styles/tokens.css', old_string: '#f00', new_string: '#b44' }, 'Done'), text('The red is calmer now.')),
  ],
)
export default {
  ...usual,
  local: { ...usual.local, sessions: [...usual.local.sessions, colors] },
  filesBack: { files: 3, edited: ['src/styles/tokens.css'], editedCount: 1, stayed: ['notes/colors.md'], stayedCount: 1 },
} satisfies World

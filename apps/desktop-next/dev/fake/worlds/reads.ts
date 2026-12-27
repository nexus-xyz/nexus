import { session, text, tool, turn } from '../data'
import type { World } from '../world'
import day from './default'

/** A session whose agent read a file by its whole path and from a line on, as Claude Code does. */
export default {
  ...day,
  local: {
    ...day.local,
    sessions: [
      session(
        'cs_reads',
        'Where is the port set?',
        { project: 'pr_app', minutes: 3 },
        turn('Where is the port set?', tool('Read', { file_path: '/home/sam/website/src/server.ts', offset: 42, limit: 20 }, '    42\tconst port = 3000'), text('In src/server.ts, line 42.')),
      ),
    ],
  },
} satisfies World

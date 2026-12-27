import { text, session, tool, turn } from '../data'
import type { World } from '../world'
import long from './long'
import workbench from './workbench'

// A day of work, for `npm run memory`: one very long session, a dozen of 60 turns, and one with terminals and files.

export const MANY = Array.from({ length: 12 }, (_, i) => `cs_work_${i}`)

export default {
  ...workbench,
  pace: 0,
  local: {
    ...workbench.local,
    sessions: [
      ...workbench.local.sessions.filter(({ row }) => row.id === 'cs_bench'),
      ...long.local.sessions.filter(({ row }) => row.id === 'cs_long'),
      ...MANY.map((id, i) =>
        session(
          id,
          `Piece of work ${i + 1}`,
          { project: 'pr_app', minutes: 20 + i },
          Array.from({ length: 60 }, (_, at) =>
            turn(`Step ${at + 1}`, tool('Read', { file_path: `src/part-${at}.ts` }, 'export const a = 1\n'.repeat(40)), text(`Step ${at + 1} of work ${i + 1} is done.\n\n\`\`\`ts\nconst part${at} = ${i}\n\`\`\``)),
          ).flat(),
        ),
      ),
    ],
  },
} satisfies World

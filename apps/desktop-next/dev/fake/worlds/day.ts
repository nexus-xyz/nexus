import { type Event, session, text, thinking, tool, turn } from '../data'
import type { World } from '../world'
import busy from './busy'

// A heavy account, for `npm run memory` and dev/interactions.ts: the sessions of `busy`, 500 in the sidebar, and one of
// more than 10,000 rows. The agent answers at its usual speed.

const huge: Event[] = Array.from({ length: 1_450 }, (_, i) =>
  turn(
    `Step ${i + 1}: check the next part`,
    thinking(`Part ${i + 1} has two callers.`),
    tool('Read', { file_path: `src/parts/part-${i + 1}.ts` }, 'export const a = 1\n'.repeat(20)),
    tool('Edit', { file_path: `src/parts/part-${i + 1}.ts`, old_string: 'old()', new_string: 'await connect()' }, 'The file was updated.'),
    tool('Bash', { command: `npm test -- part-${i + 1}` }, ' ✓ passed\n'.repeat(12)),
    text(`Part ${i + 1} is checked.\n\n- Both callers wait\n\n\`\`\`ts\nconst client = await connect({ retry: ${i % 5} })\n\`\`\``),
  ),
).flat()

export default {
  ...busy,
  pace: 1,
  local: {
    ...busy.local,
    sessions: [
      ...busy.local.sessions,
      session('cs_huge', 'Check every part', { project: 'pr_app', minutes: 2 }, huge),
      ...Array.from({ length: 425 }, (_, i) => session(`cs_more_${i}`, `Earlier work ${i + 1}`, { project: 'pr_app', minutes: 500 + i * 30 }, turn('Hello', text('Hi.')))),
    ],
  },
} satisfies World

import { type Event, session, text, thinking, tool, turn } from '../data'
import { start, type World } from '../world'

// One session with more than 1,200 rows, for scrolling and for `npm run perf`. Say "stream" there for a long answer.

const turns: Event[] = Array.from({ length: 150 }, (_, i) =>
  turn(
    `Step ${i + 1}: move the next module to the new client`,
    thinking(`Module ${i + 1} has two callers. I will change them together.`),
    tool('Read', { file_path: `src/modules/module-${i + 1}.ts` }, 'export const a = 1\n'.repeat(20)),
    tool('Edit', { file_path: `src/modules/module-${i + 1}.ts`, old_string: 'const client = old()', new_string: 'const client = await connect()' }, 'The file was updated.'),
    tool('Bash', { command: `npm test -- module-${i + 1}` }, ' ✓ passed\n'.repeat(12)),
    text(`Module ${i + 1} uses the new client.\n\n- Both callers wait for the connection\n- \`close()\` runs when the *last* one is done\n\n\`\`\`ts\nconst client = await connect({ retry: ${i % 5} })\n\`\`\``),
  ),
).flat()

export default {
  cloud: { orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }] },
  local: {
    projects: [{ id: 'pr_app', name: 'website', org: 'org_acme' }],
    start: start(['pr_app']),
    sessions: [
      session('cs_long', 'Move every module to the new client', { project: 'pr_app', minutes: 3 }, turns),
      ...Array.from({ length: 60 }, (_, i) => session(`cs_${i}`, `Older session ${i + 1}`, { project: 'pr_app', minutes: 100 + i * 60 }, turn('Hello', text('Hi.')))),
    ],
  },
} satisfies World

import { type Event, session, text, thinking, tool, turn } from '../data'
import { start, type World } from '../world'

// Sessions of 400 turns, for `npm run long`: rows of every height, pictures, a request that waits in an old part, and a
// server the agent named long ago.

const picture = (width: number, height: number) =>
  Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}"><rect width="100%" height="100%" fill="#7aa"/></svg>`).toString('base64')

const step = (i: number): Event[] => {
  const [call, result] = tool('Read', { file_path: `src/module-${i}.png` }, 'A picture.')
  return turn(
    `Step ${i}: move the next module${i % 7 === 0 ? `\n\n${'It is a long one, with more to say. '.repeat(20)}` : ''}`,
    thinking(`Module ${i} has two callers.`),
    ...(i % 9 === 0 ? [call!, { ...result!, images: [{ mediaType: 'image/svg+xml', data: picture(300, 120 + (i % 5) * 60) }] }] : tool('Read', { file_path: `src/module-${i}.ts` }, 'export const a = 1\n'.repeat(20))),
    text('First the callers.'),
    tool('Bash', { command: `npm test -- module-${i}` }, ' ✓ passed\n'.repeat(12)),
    text(`Module ${i} is done.\n\n${'- Both callers wait for the connection\n'.repeat(1 + (i % 11))}\n\`\`\`ts\n${`const client = await connect({ retry: ${i % 5} })\n`.repeat(1 + ((i * 7) % 23))}\`\`\`\n\nEND-${i}.`),
  )
}
const turns = Array.from({ length: 400 }, (_, i) => step(i + 1))
// A sub-agent and a subsession, both from long ago.
turns[1]!.splice(2, 0, ...tool('Task', { description: 'Count the modules', prompt: 'Count them' }, 'There are 400.'), ...tool('mcp__nexus_app__start_session', { prompt: 'Check the modules' }, JSON.stringify({ choice: 'new', session_id: 'cs_child' })))
const [old, ...rest] = turns
const asks: Event[] = [
  { kind: 'tool', id: 'tool_old', name: 'Bash', input: { command: 'npm run deploy' }, parent: null },
  { kind: 'approval', requestId: 'rq_old', toolUseId: 'tool_old', tool: 'Bash', input: { command: 'npm run deploy' }, description: 'Deploy the site', suggestions: [] },
]

export default {
  cloud: { orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }] },
  local: {
    projects: [{ id: 'pr_app', name: 'website', org: 'org_acme' }],
    start: start(['pr_app']),
    sessions: [
      session('cs_long', 'Move every module', { project: 'pr_app', minutes: 3 }, turns.flat()),
      session('cs_other', 'Move them again', { project: 'pr_app', minutes: 5 }, turns.flat()),
      session('cs_mid', 'Move some modules', { project: 'pr_app', minutes: 7 }, turns.slice(0, 120).flat()),
      session('cs_asks', 'Deploy and go on', { project: 'pr_app', minutes: 6 }, [...old!.slice(0, -1), ...asks, ...rest.flat()]),
      session('cs_child', 'Check the modules', { project: 'pr_app', minutes: 8, parent: 'cs_long' }, turn('Check the modules', text('All fine.'))),
      session('cs_short', 'A short one', { project: 'pr_app', minutes: 9 }, turn('Hello', text('Hi there.'))),
    ],
  },
} satisfies World

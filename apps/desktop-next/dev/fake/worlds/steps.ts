import { asks, FOR_SESSION, type Event, running, session, text, thinking, tool, turn } from '../data'
import type { World } from '../world'
import base from './default'
import { PICTURE } from './conversation'

// Cards of what an agent did, one session for each thing that a card must show well.

const own = (action: string, input: object = {}) => tool('mcp__nexus_app__do_app_action', { id: action, ...input }, '{"ok":true}')
const file = (n: number) => `src/${['auth', 'import', 'billing', 'routes'][n % 4]}/${['login', 'rows', 'plan', 'index', 'limits'][n % 5]}.ts`
const setup = (status: string, output = ''): Event => ({ kind: 'setup', id: 'set1', command: 'npm ci', status, output })
/** A sub-agent with steps of its own. `answer`: none while it works. */
function agent(description: string, steps: Event[], answer?: string): Event[] {
  const [call, result] = tool('Task', { description, subagent_type: 'Explore' }, answer)
  return [call!, ...steps.map((step) => ({ ...step, parent: call!.id })), ...(result ? [result] : [])]
}
const pictured = () => {
  const [call, result] = tool('mcp__nexus_browser__browser_screenshot', { url: 'http://localhost:5173' }, 'Taken.')
  return [call!, { ...result!, images: [{ mediaType: 'image/png', data: PICTURE }] }]
}
const LONG = 'src/a-folder-with-a-long-name/and-another-one-inside-of-it/that-goes-on-and-on/the-file-that-the-agent-was-looking-for.test.ts'

const kinds = [
  thinking('The importer reads the whole file at once. I look at it first.'),
  own('session.rename', { title: 'Fix the import' }),
  tool('Grep', { pattern: 'readAll', path: 'src' }, 'Found 3 files\nsrc/import/rows.ts\nsrc/import/csv.ts\nsrc/index.ts'),
  tool('Read', { file_path: 'src/import/rows.ts' }, 'export const rows = []'),
  tool('WebSearch', { query: 'node stream backpressure' }, 'Links: [{"title":"Backpressuring in Streams","url":"https://nodejs.org/learn/backpressure"},{"title":"Stream","url":"https://nodejs.org/api/stream.html"}]'),
  tool('WebFetch', { url: 'https://nodejs.org/api/stream.html' }, '# Stream'),
  tool('TodoWrite', { todos: [{ content: 'Read in parts', status: 'completed' }, { content: 'Run the tests', status: 'in_progress' }] }, 'ok'),
  tool('mcp__linear__get_issue', { id: 'WEB-214', title: 'The import stops at 4,000 rows' }, '{"id":"WEB-214"}'),
  tool('mcp__notes__search', { query: 'import' }, '{"results":[1,2]}'),
  tool('Edit', { file_path: 'src/import/rows.ts', old_string: 'const rows = await readAll(file)', new_string: 'for await (const part of parts(file)) {\n  await save(part)\n}' }, 'The file was updated.'),
  tool('Write', { file_path: 'src/import/parts.ts', content: 'export async function* parts() {}\n' }, 'The file was written.'),
  pictured(),
  tool('Bash', { command: 'npm test -- import' }, 'Exit code 1\n\n FAIL  import/rows.test.ts', true),
  tool('Bash', { command: 'npm test -- import' }, ' Tests  48 passed (48)'),
]

export default {
  ...base,
  local: {
    ...base.local,
    sessions: [
      session('cs_kinds', 'Every kind of step', { project: 'pr_app', minutes: 1 }, turn('Fix the import', ...kinds, text('The import reads the file in parts now.'))),
      session('cs_failed', 'Steps that failed', { project: 'pr_app', minutes: 2 }, turn('Tell the team', tool('mcp__linear__list_issues', { query: 'import' }, '{"issues":[1,2,3]}'), tool('mcp__sentry__search_issues', { query: 'import' }, 'Error: Connection timed out after 5 s', true), tool('Bash', { command: 'npm test' }, 'Exit code 1\n\n1 failed', true), tool('Edit', { file_path: 'src/import/rows.ts', old_string: 'a', new_string: 'b' }, '<tool_use_error>File has not been read yet. Read it first before writing to it.</tool_use_error>', true), text('Sentry did not answer.'))),
      session('cs_one', 'One step', { project: 'pr_app', minutes: 3 }, [...turn('Read it', tool('Read', { file_path: 'README.md' }, '# website'), text('It is short.')), ...turn('And the other one?', thinking('It is the same.'), text('That one too.')), ...turn('Post it', tool('mcp__claude_ai_Slack__slack_send_message', { channel: '#releases' }, 'channel_not_found', true), text('It did not go out.'))]),
      session('cs_long', 'Fifty steps', { project: 'pr_app', minutes: 4, busy: true }, running('Read all of it', ...Array.from({ length: 50 }, (_, n) => (n % 7 === 3 ? tool('Bash', { command: `npm test -- ${n}` }, 'ok') : tool('Read', { file_path: file(n) }, 'x'))), tool('Bash', { command: 'npm run build' }))),
      session('cs_waits', 'One step waits', { project: 'pr_app', minutes: 5, busy: true }, running('Post it', tool('mcp__linear__list_issues', { query: 'release' }, '{"issues":[1,2,3]}'), tool('Read', { file_path: 'CHANGELOG.md' }, 'x'), asks('mcp__claude_ai_Slack__slack_send_message', { channel: '#releases', text: 'Version 2.4 is out' }, null, [FOR_SESSION]))),
      session('cs_asks', 'Several wait', { project: 'pr_app', minutes: 5, busy: true }, running('Get it out', asks('Bash', { command: 'npm install && npm test -- --run src/import/rows.test.ts', description: 'Install and test the import' }, null, [FOR_SESSION]), asks('Edit', { file_path: 'src/import/rows.ts', old_string: 'const LIMIT = 4000', new_string: 'const LIMIT = 40000' }), asks('mcp__linear__create_issue', { title: 'The import stops at 4,000 rows', team: 'Website', priority: 2, description: 'Large files lose rows.\nRead them in parts.' }))),
      session('cs_agents', 'Sub-agents', { project: 'pr_app', minutes: 6 }, [
        ...turn('Look at both', tool('Read', { file_path: 'README.md' }, 'x'), agent('Find every caller of the limiter', [...tool('Grep', { pattern: 'limit' }, 'Found 6 files'), ...tool('Read', { file_path: 'src/limit.ts' }, 'x')], 'Six callers.'), agent('Read the billing hooks', tool('Read', { file_path: 'src/billing.ts' }, 'x'), 'Nothing to change.'), text('Six callers, and nothing in billing.')),
        ...turn('And the routes?', agent('Read the routes', [...tool('Glob', { pattern: 'src/routes/**' }, 'src/routes/a.ts\nsrc/routes/b.ts'), ...tool('Read', { file_path: 'src/routes/a.ts' }, 'x')], 'Two routes.'), text('There are two.')),
      ]),
      session('cs_setup', 'A new worktree', { project: 'pr_app', minutes: 7, busy: true }, [{ kind: 'user', text: 'Start' }, setup('running', 'added 214 packages\n')]),
      session('cs_names', 'Long names', { project: 'pr_app', minutes: 8 }, turn('Look', tool('Read', { file_path: LONG }, 'x'), tool('Bash', { command: `cat ${LONG} | grep -n "something that is long" | sort | uniq -c | sort -rn | head -20` }, 'Exit code 2\n\nno', true), tool('mcp__a_server_with_a_very_long_name_of_its_own__do_something_with_many_words', { title: 'A title that is far too long for one line of a small window, and goes on' }, '{"items":[1]}'), tool('mcp__sentry__search_issues', { query: 'import' }, `Error: ${'The server did not answer in time and closed the connection. '.repeat(4)}`, true), text('Done.'))),
      session('cs_release', 'Release 2.4', { project: 'pr_app', minutes: 0 }),
      ...base.local.sessions,
    ],
  },
} satisfies World


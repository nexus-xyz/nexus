import { asks, CLOUD, id, running, session, text, thinking, tool, turn } from '../data'
import { cloudStart, start, type World } from '../world'

// An ordinary day: three projects, and sessions in every state.

const ANSWER = `The redirect lost its \`next\` parameter because \`login.ts\` read it **after** the session was made.

What I changed:

1. Read \`next\` before the session starts, and keep it in the signed state
2. Refuse addresses that leave the site

\`\`\`ts
export function safeNext(next: string | null): string {
  return next?.startsWith('/') && !next.startsWith('//') ? next : '/'
}
\`\`\`

All 48 tests pass. Do you want me to open a pull request?`

const TESTS = Array.from({ length: 48 }, (_, i) => ` ✓ auth/login.test.ts > case ${i + 1} (${2 + (i % 7)} ms)`).join('\n') + '\n\n Test Files  6 passed (6)\n      Tests  48 passed (48)'

export default {
  mcpServers: [
    { kind: 'add', server: { name: 'sentry', runs: { kind: 'command', command: 'npx', args: ['-y', '@sentry/mcp-server'] }, secrets: [{ name: 'SENTRY_ACCESS_TOKEN', value: 'made-up' }] } },
    { kind: 'add', server: { name: 'linear', runs: { kind: 'url', url: 'https://mcp.linear.example/mcp' }, secrets: [{ name: 'Authorization' }] } },
    { kind: 'add', server: { name: 'playwright', runs: { kind: 'command', command: 'npx', args: ['@playwright/mcp@latest'] } } },
    { kind: 'turn', name: 'playwright', on: false },
  ],
  settings: [
    { hooks: { kind: 'add', event: 'turnFinished', command: 'say Done', timeoutSecs: 30 } },
    { hooks: { kind: 'add', event: 'settled', command: './scripts/after-merge.sh' } },
    { localHistory: true, worktrees: { branchPrefix: 'sam/' } },
  ],
  cloud: {
    orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }],
    projects: [{ id: 'pr_docs', name: 'docs', org: 'org_acme' }],
    sessions: [
      session('cs_docs', 'Rewrite the quick start', { project: 'pr_docs', where: CLOUD, minutes: 55 }, turn('Make the quick start shorter', text('It is now four steps.'))),
      session('cs_deploy', 'Move the docs build to the new runner', { project: 'pr_docs', where: CLOUD, minutes: 180, state: 'failed' }, turn('Move the build', text('The runner has no Node 22 image.'))),
    ],
    start: cloudStart(['pr_docs']),
  },
  local: {
    projects: [
      { id: 'pr_app', name: 'website', org: 'org_acme' },
      { id: 'pr_api', name: 'api', org: 'org_acme' },
    ],
    start: start(['pr_app', 'pr_api']),
    // What "@" finds at home, before a session in the project.
    projectFolders: {
      pr_app: {
        files: {
          'README.md': { text: '# website\n' },
          'src/auth/login.ts': { text: 'export async function login() {}\n' },
          'src/auth/session.ts': { text: 'export const session = {}\n' },
          'src/routes/index.ts': { text: 'export default []\n' },
          'notes/todo.md': { text: 'Fix the redirect\n', git: 'untracked' },
        },
      },
    },
    sessions: [
      session(
        'cs_login',
        'Fix the login redirect',
        { project: 'pr_app', minutes: 6 },
        [
          ...turn(
            'People land on the home page after they sign in, not on the page they came from. Can you fix that?',
            thinking('The redirect probably loses its parameter on the way. I should look at the login handler first, then at the tests.'),
            tool('Grep', { pattern: 'next=', path: 'src' }, 'src/auth/login.ts:42\nsrc/auth/login.ts:58\nsrc/routes/index.ts:12'),
            tool('Read', { file_path: 'src/auth/login.ts' }, 'import { session } from "./session"\n\nexport async function login(request: Request) {\n  const user = await verify(request)\n}'),
            tool('Edit', { file_path: 'src/auth/login.ts', old_string: 'const user = await verify(request)\nconst next = url.searchParams.get("next")', new_string: 'const next = safeNext(url.searchParams.get("next"))\nconst user = await verify(request)' }, 'The file was updated.'),
            tool('Bash', { command: 'npm test -- auth', description: 'Run the auth tests' }, TESTS),
            text(ANSWER),
          ),
        ],
        {
          workspace: {
            files: {
              'src/auth/login.ts': { text: 'const next = safeNext(url.searchParams.get("next"))\nconst user = await verify(request)\n', was: 'const user = await verify(request)\nconst next = url.searchParams.get("next")\n', git: 'tracked' },
              'src/auth/next.ts': { text: 'export function safeNext(next: string | null): string {\n  return next?.startsWith("/") && !next.startsWith("//") ? next : "/"\n}\n', git: 'untracked' },
              'README.md': { text: '# Website\n', was: '# Website\n', git: 'tracked' },
              'package.json': { text: '{ "name": "website" }\n', was: '{ "name": "website" }\n', git: 'tracked' },
            },
          },
        },
      ),
      session(
        'cs_deps',
        'Update the dependencies',
        { project: 'pr_app', minutes: 2 },
        running('Update everything that is safe to update', text('Three packages have a new minor version. I will install them and run the tests.'), asks('Bash', { command: 'npm install react@19.3.1 vite@8.4.4 && npm test' }, 'Install the new versions and run the tests')),
      ),
      session('cs_dark', 'Add a dark theme', { project: 'pr_app', minutes: 1 }, running('Add a dark theme that follows the system', thinking('Tokens first, then components.'), tool('Read', { file_path: 'src/styles/tokens.css' }, ':root { --bg: #fff }'), tool('Bash', { command: 'npm run build' }))),
      session('cs_images', 'Make the images smaller', { project: 'pr_app', minutes: 60 * 26 }, turn('The hero image is 4 MB', tool('Bash', { command: 'npx sharp-cli -i hero.png -o hero.avif' }, 'done'), text('It is 180 KB now.'))),
      session('cs_seo', 'Write descriptions for each page', { project: 'pr_app', minutes: 60 * 50 }, turn('Write them', text('Done.'))),
      session('cs_rate', 'Limit sign-ups by address', { project: 'pr_api', minutes: 35, listing: { pinned: true } }, turn('Limit sign-ups to five an hour for each address', tool('Write', { file_path: 'src/limit.ts', content: 'export const LIMIT = 5\nexport const WINDOW_MS = 3_600_000\n' }, 'The file was written.'), text('Each address can now sign up five times an hour.'))),
      session(
        'cs_dates',
        'Pick a date library',
        { project: 'pr_api', minutes: 12 },
        running('Which date library should we use?', text('Two fit. One question first.'), [
          {
            kind: 'approval',
            requestId: id('rq'),
            toolUseId: id('tool'),
            tool: 'AskUserQuestion',
            input: {
              questions: [
                { question: 'Which library do you want?', header: 'Library', multiSelect: false, options: [{ label: 'date-fns', description: 'Small functions, no classes' }, { label: 'Luxon', description: 'Time zones are part of it' }] },
              ],
            },
            description: null,
            suggestions: [],
          },
        ]),
      ),
    ],
  },
} satisfies World

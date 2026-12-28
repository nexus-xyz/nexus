import { asks, id, running, session, text, thinking, tool, turn } from '../data'
import { start, type World } from '../world'

// What a session shows less often: a diff of thousands of lines, a command that failed or still runs, a question
// without words, a question that stops nothing, and a session where nothing was said.

const lines = (n: number, word: string) => Array.from({ length: n }, (_, at) => `export const ${word}${at} = ${at}`).join('\n')
const question = (questions: object[], more: object = {}) => ({ kind: 'approval', requestId: id('rq'), toolUseId: id('tool'), tool: 'AskUserQuestion', input: { questions, ...more }, description: null, suggestions: [] })
const PROSE = [
  'Use `npm run build` first. Every step is **in order**, and _none_ is ~~optional~~ skipped.',
  '1. Build the site\n2. Check it\n   - on a phone\n   - on a slow line\n3. Release it',
  '- [x] Links\n- [ ] Pictures',
  '> The old address keeps working for a month.',
  '```ts\nexport const address = (page: string) => `https://website.example/${page}?with=a-very-long-query-that-goes-on-and-on-and-on-until-it-is-wider-than-the-column-of-the-conversation&and=more`\n```',
  '```python\ndef total(prices):\n    return sum(price for price in prices if price > 0)\n```',
  '| Page | Size | Loads in | First words | Last changed | Who | What to do next |\n| --- | ---: | ---: | --- | --- | --- | --- |\n| Home | 180 KB | 0.8 s | Bread, every morning | Monday | Ana | Make the hero picture smaller |\n| Prices | 90 KB | 0.4 s | What it costs | Tuesday | Sam | Nothing |',
].join('\n\n')

export default {
  cloud: { orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }] },
  local: {
    projects: [
      { id: 'pr_app', name: 'website', org: 'org_acme' },
      { id: 'pr_new', name: 'recipes', org: 'org_acme' },
    ],
    start: start(['pr_app']),
    sessions: [
      session('cs_empty', 'Nothing yet', { project: 'pr_app', minutes: 3 }),
      session('cs_prose', 'Release the site', { project: 'pr_app', minutes: 4 }, turn('How do we release it?', text(PROSE))),
      session('cs_huge', 'Rename everything', { project: 'pr_app', minutes: 5 }, turn('Rename them all', tool('Edit', { file_path: 'src/names.ts', old_string: lines(1100, 'old'), new_string: lines(1200, 'fresh') }, 'Done.'), text('All renamed.'))),
      session('cs_failed', 'Build the site', { project: 'pr_app', minutes: 6 }, turn('Build it', tool('Bash', { command: 'npm run build', description: 'Build the site' }, "error: Cannot find module './next'", true), text('The build failed.'))),
      session('cs_command', 'Watch the tests', { project: 'pr_app', minutes: 1 }, running('Watch the tests', thinking('I start them.'), tool('Bash', { command: 'npm run test:watch', description: 'Watch the tests' }))),
      session('cs_aside', 'Name the release', { project: 'pr_app', minutes: 2 }, running('Name the release', [question([{ question: 'Which name do you like?', header: 'Name', multiSelect: false, options: [{ label: 'Rye' }, { label: 'Wheat' }, { label: 'Spelt' }] }], { isBlocking: false })])),
      session('cs_wordless', 'Pick a colour', { project: 'pr_app', minutes: 2 }, running('Pick a colour', [question([])])),
      session('cs_two', 'Set up the shop', { project: 'pr_app', minutes: 2 }, running('Set it up', [question([{ question: 'Which country?', header: 'Country', multiSelect: false, options: [{ label: 'Portugal' }, { label: 'Brazil' }] }, { question: 'Which payments?', header: 'Payments', multiSelect: true, options: [{ label: 'Cards' }, { label: 'Invoices' }] }])])),
      session('cs_order', 'Clean the shop', { project: 'pr_app', minutes: 2 }, running('Clean it', [...asks('Bash', { command: 'rm -rf cache' }, 'Remove the cache'), question([{ question: 'Keep the pictures?', header: 'Pictures', multiSelect: false, options: [{ label: 'Yes' }, { label: 'No' }] }])])),
    ],
  },
} satisfies World

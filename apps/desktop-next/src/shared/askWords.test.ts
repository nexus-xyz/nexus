import { expect, test } from 'vitest'
import { asked, asksIn } from './askWords'

test('a command shown whole can be allowed from the notification, a cut or many-line one cannot', () => {
  expect(asked('Bash', { command: 'npm test' })).toEqual({ kind: 'approval', body: 'Wants to run: npm test', allow: true })
  expect(asked('Bash', { command: 'a'.repeat(200) }).allow).toBe(false)
  expect(asked('Bash', { command: 'ls\nrm -rf /' }).allow).toBe(false)
  expect(asked('Write', { file_path: 'a.md' })).toMatchObject({ body: 'Wants to write: a.md', allow: false })
  expect(asked('mcp__linear__save_issue', {}).body).toBe('Wants to use save_issue (linear)')
  expect(asked('AskUserQuestion', { questions: [{ question: 'Which base?' }, { question: 'Squash?' }] })).toMatchObject({ kind: 'question', body: 'Asks: Which base? (and 1 more)' })
})

test.each([
  ['Bash', { command: 'cargo test', description: 'Run the tests', timeout: 5 }, true],
  ['WebFetch', { url: 'https://example.com' }, true],
  // The notification does not say the prompt.
  ['WebFetch', { url: 'https://example.com', prompt: 'Read it' }, false],
  ['Bash', { command: 'make', additionalPermissions: { network: true } }, false],
  // These count as a space at the end, and would go without a word.
  ['Bash', { command: 'ls\uFEFF' }, false],
  ['Bash', { command: 'ls\u2028' }, false],
  ['exec_command', { cmd: 'ls' }, false],
  ['Bash', { command: 'cd x\nrm -rf y' }, false],
  ['Bash', { command: 'x'.repeat(121) }, false],
  ['Bash', { command: 'make', dangerouslyDisableSandbox: true }, false],
  ['Bash', { command: 'make', cwd: '/elsewhere' }, false],
  ['Bash', { command: 'echo "a  b"' }, false],
  ['Bash', { command: 'ls \u202Etxt.x' }, false],
  ['Edit', { file_path: 'a.rs' }, false],
] as const)('allows from a notification only what it shows whole: %s %j', (tool, input, allow) => {
  expect(asked(tool, input).allow).toBe(allow)
})

test('writes hidden characters out', () => {
  expect(asked('Bash', { command: 'ls \u202Ex' }).body).toBe('Wants to run: ls ⟨U+202E⟩x')
  expect(asked('Bash', { command: 'ls\uFEFF -a\u2028b' }).body).toBe('Wants to run: ls⟨U+FEFF⟩ -a⟨U+2028⟩b')
})

test("a sub-agent's request names the sub-agent", () => {
  const events = [
    { kind: 'tool', id: 'call_1', name: 'Agent', input: { description: 'Read the auth tests' } },
    { kind: 'task', taskId: 'task_1', toolUseId: 'call_1', status: 'running', description: 'other words' },
    { kind: 'approval', requestId: 'a', tool: 'Bash', input: { command: 'rg -n token src/' }, parent: 'call_1' },
    { kind: 'approval', requestId: 'b', tool: 'AskUserQuestion', input: {}, parent: 'task_1' },
    { kind: 'approval', requestId: 'c', tool: 'Bash', input: { command: 'ls' } },
  ]
  const found = asksIn(events)
  expect(found.get('a')!.body).toBe('The sub-agent “Read the auth tests” wants to run: rg -n token src/')
  expect(found.get('b')!.body).toBe('The sub-agent “Read the auth tests” has a question for you')
  expect(found.get('c')!.body).toBe('Wants to run: ls')
})

test('what Nexus would send is told, and never allowed from the notification', () => {
  const { body, allow } = asked('nexus_write', { summary: 'Email Ana the notes' })
  expect(allow).toBe(false)
  expect(body).toContain('Email Ana the notes')
})

test('a secret is asked for by its name, and never given from the notification', () => {
  expect(asked('request_secret', { name: 'NPM_TOKEN', reason: 'To publish' }, 'Use request_secret')).toEqual({ kind: 'approval', allow: false, body: 'Asks for a secret: NPM_TOKEN' })
  expect(asked('request_secret', {}).body).toBe('Asks for a secret')
})

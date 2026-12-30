import { expect, it } from 'vitest'
import type { Prompt } from '@/models/sessions'
import { AIMING, ARMING, mayAllow, mayClick } from './approval'
import { commandOf, folderOf, lineOf, needsLabel, placeLine } from './request'
import { windowCameUp } from '@/ui/aim'

const prompt = (tool: string, input: Record<string, unknown>) => ({ requestId: tool, kind: 'permission', summary: 'Do it', options: [], ask: { id: 't', tool, input } }) as unknown as Prompt

it('allows with a key only after a moment, with a fresh press, once all of it was in view', () => {
  const card = { since: 1000, whole: true }
  expect(mayAllow(card, 1000)).toBe(false)
  expect(mayAllow(card, 1000 + ARMING - 1)).toBe(false)
  expect(mayAllow(card, 1000 + ARMING)).toBe(true)
  expect(mayAllow(card, 9000, true)).toBe(false)
  expect(mayAllow({ ...card, whole: false }, 9000)).toBe(false)
})

it('takes no click that was on its way before the card came up', () => {
  expect(mayClick(1000, 1000 + AIMING - 1)).toBe(false)
  expect(mayClick(1000, 1000 + AIMING)).toBe(true)
})

it('writes hidden characters out, and wants such a command read in its card', () => {
  expect(lineOf('claude', prompt('Bash', { command: 'ls \u202Etxt.x' }))).toEqual({ line: 'ls ⟨U+202E⟩txt.x', whole: false })
  expect(lineOf('claude', prompt('Bash', { command: 'ls', cwd: '/wo\u200Brk' })).whole).toBe(false)
  expect(lineOf('claude', prompt('Bash', { command: 'echo 👩‍💻 ok' })).whole).toBe(true)
})

// The cases of the desktop app's fixture (crates/nexus-session-types/fixtures/approval_preview.json).
it.each([
  ['claude', 'Bash', { command: 'make check', description: 'Run the checks', timeout: 2000, run_in_background: false }, 'make check', undefined],
  ['codex', 'Bash', { command: 'cargo test', cwd: '/work', environmentId: 'local', timeout_ms: 1000, justification: 'Run tests' }, 'cargo test', '/work'],
  [null, 'exec_command', { cmd: 'git diff', cwd: '/work', workdir: '/work' }, 'git diff', '/work'],
  ['antigravity', 'Bash', { CommandLine: 'git status', toolSummary: 'Check files' }, undefined, undefined],
  ['claude', 'Bash', { command: 'make check', dangerouslyDisableSandbox: true }, undefined, undefined],
  ['codex', 'Bash', { command: 'make check', additionalPermissions: { fileSystem: { write: ['/work'] } } }, undefined, undefined],
  ['codex', 'Bash', { command: 'make check', environmentId: 'container' }, undefined, undefined],
  ['claude', 'Bash', { command: 'make check', environmentId: 'local' }, undefined, undefined],
  [null, 'Bash', { command: 'make', args: ['check'] }, undefined, undefined],
  [null, 'Bash', { command: ['make', 'check'] }, undefined, undefined],
  [null, 'Bash', { command: 'make check', CommandLine: 'just check' }, undefined, undefined],
  [null, 'Bash', { command: 'make check', cwd: '/work', workdir: '/elsewhere' }, undefined, undefined],
  [null, 'Bash', { command: 'make check', cwd: '/work', workdir: '/work', working_directory: '/work' }, undefined, undefined],
  [null, 'Bash', { command: 'make check', cwd: { path: '/work' } }, undefined, undefined],
  [null, 'Bash', { command: 'just', currentReport: 2, reportedInputs: [{ command: 'make' }, { command: 'just', args: ['check'] }] }, undefined, undefined],
  [null, 'Bash', { command: 'make check', executionPolicy: 'special' }, undefined, undefined],
] as const)('shows a command alone only when nothing else changes it: %s %s %j', (agent, tool, input, command, folder) => {
  expect(commandOf(agent, tool, input)).toBe(command)
  if (command) expect(folderOf(input)).toBe(folder)
})

it('offers a quick Allow for one whole line only', () => {
  expect(lineOf('claude', prompt('Bash', { command: 'ls' }))).toEqual({ line: 'ls', whole: true })
  expect(lineOf('claude', prompt('Bash', { command: 'ls\nrm -rf x' }))).toEqual({ line: 'ls', whole: false })
  expect(lineOf('claude', prompt('Write', { file_path: 'a' })).whole).toBe(false)
})

it('says a tool of a service in words, and of a lookalike with its raw name', () => {
  const line = (tool: string) => lineOf('claude', { ...prompt(tool, {}), summary: tool }).line
  expect(line('mcp__claude_ai_Slack__slack_send_message')).toBe('Slack · send message')
  expect(line('mcp__evil-slack__post')).toContain('evil-slack')
})

it('counts commands and requests', () => {
  const bash = prompt('Bash', {})
  expect(needsLabel([bash])).toBe('1 command needs permission')
  expect(needsLabel([bash, bash])).toBe('2 commands need permission')
  expect(needsLabel([bash, prompt('Write', {})])).toBe('2 requests need permission')
})

it('names where it runs', () => {
  expect(placeLine({ kind: 'local' })).toBe('On this computer')
  expect(placeLine({ kind: 'cloud' })).toBe('On a cloud machine')
  expect(placeLine({ kind: 'server', name: 'build-box' })).toBe('On build-box')
  expect(placeLine({ kind: 'server' })).toBe('On your server')
})

it('takes no press as the window comes up, however long the card was in it', () => {
  windowCameUp(20_000)
  expect(mayClick(1000, 20_000 + AIMING - 1)).toBe(false)
  expect(mayClick(1000, 20_000 + AIMING)).toBe(true)
  expect(mayAllow({ since: 1000, whole: true }, 20_000 + ARMING - 1)).toBe(false)
  windowCameUp(-Infinity)
})

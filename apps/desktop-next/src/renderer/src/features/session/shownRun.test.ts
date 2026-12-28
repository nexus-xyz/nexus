import { expect, it } from 'vitest'
import { leftToPerson, toolDetail, toolWords } from '@/lib/toolWords'

it("says Nexus's terminal tool in the words of a command, with the command", () => {
  for (const name of ['mcp__nexus_app__terminal_run', 'terminal_run']) {
    expect(toolWords(name).done).toBe('Ran')
    expect(toolDetail({ request_id: 'dev', command: 'npm run dev \\\n  --port 5173' })).toBe('npm run dev \\')
  }
  // Another server's tool of the same name is not ours.
  expect(toolWords('mcp__other__terminal_run').done).toBe('other · terminal run')
})

it('does not say a command ran that was left to the person', () => {
  const record = (status: string) => JSON.stringify({ id: 'c1', command: 'touch baked.txt', status, exitCode: null })
  expect(leftToPerson('mcp__nexus_app__terminal_run', record('awaitingUser'))).toBe(true)
  expect(leftToPerson('mcp__nexus_app__terminal_run', record('running'))).toBe(false)
  expect(leftToPerson('Bash', record('awaitingUser'))).toBe(false)
  expect(leftToPerson('mcp__nexus_app__terminal_run', undefined)).toBe(false)
})

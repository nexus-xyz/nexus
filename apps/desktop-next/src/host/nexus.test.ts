import { mkdtempSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { beforeEach, expect, it, vi } from 'vitest'

let dir = ''
vi.mock('./paths', () => ({ configDir: () => dir }))
const { keepFor, NexusAgent } = await import('./nexus')

beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'nexus-agent-'))
})

it('keeps the id of a conversation for each person and organization, and not who they are', () => {
  keepFor('ana@acme').write('dsk-1')
  keepFor('ana@home').write('dsk-2')
  expect([keepFor('ana@acme').read(), keepFor('ana@home').read(), keepFor('bo@acme').read()]).toEqual(['dsk-1', 'dsk-2', undefined])
  const file = join(dir, 'nexus-conversation.json')
  expect(readFileSync(file, 'utf8')).not.toContain('ana')
  if (process.platform !== 'win32') expect(statSync(file).mode & 0o777).toBe(0o600)
  keepFor('ana@acme').write(undefined)
  expect([keepFor('ana@acme').read(), keepFor('ana@home').read()]).toEqual([undefined, 'dsk-2'])
})

it('starts anew from a file that does not read', () => {
  writeFileSync(join(dir, 'nexus-conversation.json'), '{"half')
  expect(keepFor('ana').read()).toBeUndefined()
  keepFor('ana').write('dsk-3')
  expect(keepFor('ana').read()).toBe('dsk-3')
})

it('is there only for somebody who is signed in, and is another for the next person', () => {
  const agent = new NexusAgent({ gateway: { base: 'https://api.nexus.inc', token: 't' } } as never, 'test')
  expect(agent.server()).toBeUndefined()
  agent.turnTo('ana')
  const first = agent.server()
  expect(first).toBeDefined()
  expect(agent.server()).toBe(first)
  agent.turnTo('bo')
  expect(agent.server()).not.toBe(first)
  agent.turnTo(null)
  expect(agent.server()).toBeUndefined()
})

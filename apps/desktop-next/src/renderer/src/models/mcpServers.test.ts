import { expect, it } from 'vitest'
import type { McpServer, McpServerInput } from '@shared/nexus-kit/protocol/types'
import { missingOf, offersOf, runsOf, serverOf } from './mcpServers'

const typed = { name: ' sentry ', remote: false, command: ' npx ', args: '-y\n\n  @sentry/mcp-server ', url: 'https://left.example', secrets: [{ name: 'TOKEN', value: 's3cret' }, { name: 'KEPT', value: '' }, { name: ' ', value: 'x' }] }

it('sends one argument a line, and no value where the saved one stays', () => {
  expect(serverOf(typed)).toEqual({ name: 'sentry', runs: { kind: 'command', command: 'npx', args: ['-y', '@sentry/mcp-server'] }, secrets: [{ name: 'TOKEN', value: 's3cret' }, { name: 'KEPT' }] })
})

it('sends only the address of a remote server', () => {
  expect(serverOf({ ...typed, remote: true, url: ' https://mcp.linear.example/mcp ' }).runs).toEqual({ kind: 'url', url: 'https://mcp.linear.example/mcp' })
})

it('names what has no value yet', () => {
  expect(missingOf({ secrets: [{ name: 'A', saved: true }, { name: 'B', saved: false }] })).toEqual(['B'])
})

it('shows a command as it is, with nothing hidden', () => {
  expect(runsOf({ kind: 'command', command: 'npx', args: ['-y', '@sentry/mcp-server@1.2'] })).toBe('npx -y @sentry/mcp-server@1.2')
  expect(runsOf({ kind: 'command', command: 'sh', args: ['-c', "echo 'a'; rm x", '', 'a\nb', 'x\u202ey'] })).toBe(`sh -c 'echo '\\''a'\\''; rm x' '' 'a[U+000A]b' 'x[U+202E]y'`)
  expect(runsOf({ kind: 'url', url: 'https://a.example/\u200bmcp' })).toBe('https://a.example/[U+200B]mcp')
})

it('adds beside the servers there are, never over one, and never the same one twice', () => {
  const runs = (command: string) => ({ kind: 'command' as const, command })
  const have: McpServer[] = [{ name: 'Sentry', on: true, runs: runs('old'), secrets: [] }, { name: 'sentry-2', on: false, runs: runs('older'), secrets: [] }]
  const wanted: McpServerInput[] = [{ name: 'sentry', runs: runs('new') }, { name: 'other', runs: runs('older') }, { name: 'again', runs: runs('new') }, { name: 'free', runs: runs('free') }]
  expect(offersOf(wanted, have).map(({ server, was, same }) => [server.name, was, same])).toEqual([
    ['sentry-3', 'sentry', undefined],
    ['other', undefined, 'sentry-2'],
    ['again', undefined, 'sentry-3'],
    ['free', undefined, undefined],
  ])
})

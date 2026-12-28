import { expect, it } from 'vitest'
import { shareable } from './mcp'
import type { McpServerInput } from './nexus-kit/protocol/types'
import type { Rest } from './rest/api'
import calls from './rest/catalog/calls'

const K = 'q7RtY2mVx9LpZ4sWc8NbK1hJ6dGf3TaE'
const run = (command: string, ...args: string[]): McpServerInput => ({ name: 'x', runs: { kind: 'command', command, args } })
const at = (url: string): McpServerInput => ({ name: 'x', runs: { kind: 'url', url } })

it('publishes a command or an address and the names of the values, never a value', () => {
  expect(shareable({ name: 'Sentry', runs: { kind: 'command', command: 'npx', args: ['-y', '@sentry/mcp-server'] }, secrets: [{ name: 'TOKEN', value: K }] })).toEqual({ server: { name: 'sentry', runs: { kind: 'command', command: 'npx', args: ['-y', '@sentry/mcp-server'] }, secrets: [{ name: 'TOKEN' }] } })
  expect(shareable(at('https://mcp.linear.example/mcp'))).toHaveProperty('server')
})

it('leaves out what could give something away', () => {
  const never = [run('npx', '--token', 'hunter2'), run('npx', '--password=hunter2'), run('npx', K), run('node', '/home/sam/server.js'), run('node', '--root=~/notes'), run('C:\\tools\\mcp.exe'), run('docker', '-v', '/Users/sam/x:/x'), at('http://x.example/mcp'), at('https://localhost/mcp'), at('https://10.0.0.4/mcp'), at('https://wiki.internal/mcp'), at(`https://x.example/s/${K}/mcp`), at('https://x.example/mcp?key=a'), at('https://me:pw@x.example/mcp'), { ...run('npx'), secrets: [{ name: 'lower' }] }, { ...at('https://x.example/mcp'), secrets: [{ name: K }] }]
  for (const one of never) expect(shareable(one), JSON.stringify(one)).toHaveProperty('why')
})

it('is asked again where the setup goes out', async () => {
  const sent: unknown[] = []
  const send = (calls as Record<string, (params: object, rest: Rest) => Promise<unknown>>)['catalog.publishSetup']!
  const rest = { post: async (_path: string, body: unknown) => (sent.push(body), { handle: 'sam', slug: 'my-setup' }) } as unknown as Rest
  await expect(send({ skills: [], servers: [run('npx', '--token', 'hunter2')] }, rest)).rejects.toThrow("x can't be published")
  expect(sent).toEqual([])
  await send({ skills: [{ id: 's', version: 2 }], servers: [{ ...run('npx'), secrets: [{ name: 'TOKEN', value: K }] }, at('https://x.example/mcp')] }, rest)
  expect(sent).toEqual([{ kind: 'setup', visibility: 'public', slug: 'my-setup', title: 'My setup', summary: 'My setup: 1 skill and 2 MCP servers.', manifest: { skills: [{ id: 's', version: 2 }], rules: [], mcpServers: [{ name: 'x', transport: 'stdio', command: 'npx', args: [], env: ['TOKEN'] }, { name: 'x', transport: 'http', url: 'https://x.example/mcp', env: [] }] } }])
})

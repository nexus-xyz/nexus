import { describe, expect, it } from 'vitest'
import type { Rest } from './api'
import type { Install } from './catalog'
import calls from './catalog/calls'

const preview = (kind: string, manifest: object) => {
  const answer = { handle: 'ada', slug: 'orders', kind, title: 'Orders', trust: 'community', version: 1, contentHash: 'c', approval: 'permissions', manifest, revision: `r1:${'a'.repeat(64)}` }
  const read = (calls as Record<string, (params: object, rest: Rest) => Promise<unknown>>)['catalog.preview']!
  return read({ handle: 'ada', slug: 'orders' }, { get: async () => answer } as unknown as Rest) as Promise<Install>
}

describe('an MCP server of the catalog', () => {
  it('is its whole command, the names of what it needs and where to read about it', async () => {
    const item = await preview('mcp', { server: { name: 'ada.orders', transport: 'stdio', command: 'uvx', args: ['orders', '--all'], env: ['TOKEN', 'TOKEN'] }, homepage: 'https://orders.example', repository: 'javascript:alert(1)' })
    expect(item.servers).toEqual([{ name: 'ada-orders', runs: { kind: 'command', command: 'uvx', args: ['orders', '--all'] }, secrets: [{ name: 'TOKEN' }] }])
    expect(item.source).toBe('https://orders.example')
  })
  it('is refused when it is not clear what would run', async () => {
    const bad = [{}, { name: 'x' }, { name: '.', command: 'npx' }, { name: 'x', command: 'npx', url: 'https://x.example' }, { name: 'x', url: 'http://x.example' }, { name: 'x', url: 'file:///x' }, { name: 'x', command: 'npx', args: ['-y', 7] }]
    for (const server of bad) {
      await expect(preview('mcp', { server }), JSON.stringify(server)).rejects.toThrow("Couldn't check this item")
      await expect(preview('setup', { mcpServers: [server] })).rejects.toThrow("Couldn't check this item")
    }
  })
})

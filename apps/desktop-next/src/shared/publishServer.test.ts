import { expect, it } from 'vitest'
import { EMPTY_SERVER, serverItem, slugOf } from './publishServer'

const good = { ...EMPTY_SERVER, title: 'Weather MCP', slug: 'weather-mcp', summary: 'Forecasts', line: 'npx -y "@acme/weather mcp"', names: 'ACME_API_KEY, ACME_REGION', repository: 'https://github.com/acme/weather' }

it('makes the manifest of a command and of an address', () => {
  expect(serverItem(good)).toEqual({
    manifest: { server: { name: 'weather', transport: 'stdio', command: 'npx', args: ['-y', '@acme/weather mcp'], env: ['ACME_API_KEY', 'ACME_REGION'] }, repository: 'https://github.com/acme/weather' },
  })
  expect(serverItem({ ...good, runs: 'url', line: 'https://mcp.acme.com/mcp', names: 'Authorization' })).toMatchObject({ manifest: { server: { transport: 'http', url: 'https://mcp.acme.com/mcp', env: ['Authorization'] } } })
})

it.each([
  ['a key in the command', { line: 'npx acme --token ghp_0123456789abcdefghij' }, 'line'],
  ['a value for a name', { names: 'ACME_API_KEY=abc' }, 'names'],
  ['a shell', { line: '$(curl) x' }, 'line'],
  ['an address that is not https', { runs: 'url' as const, line: 'http://mcp.acme.com', names: '' }, 'line'],
  ['nowhere to read about it', { repository: '' }, 'repository'],
])('refuses %s', (_, change, field) => {
  expect(serverItem({ ...good, ...change })).toHaveProperty(['problems', field])
})

it('makes the address from the name', () => expect(slugOf('  Café & Weather: MCP! ')).toBe('cafe-weather-mcp'))

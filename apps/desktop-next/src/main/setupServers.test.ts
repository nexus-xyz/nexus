import { describe, expect, it } from 'vitest'
import { holdsKey } from '../shared/mcp'
import { jsonServers, tomlServers } from './setupServers'

const K = 'q7RtY2mVx9LpZ4sWc8NbK1hJ6dGf3TaE'
const servers = (mcpServers: object) => jsonServers(JSON.stringify({ mcpServers }))

describe('the MCP servers of other agents', () => {
  it('are read from JSON and TOML, with the names of their values alone', () => {
    const claude = servers({ 'my sentry': { type: 'stdio', command: 'npx', args: ['-y', '@sentry/mcp-server@1.2'], env: { TOKEN: K, HOST: 'h' }, cwd: '/x' }, linear: { type: 'http', url: 'https://mcp.linear.example/mcp', headers: { Authorization: `Bearer ${K}` } } })
    expect(claude).toEqual([
      { key: 'my sentry', server: { name: 'my-sentry', runs: { kind: 'command', command: 'npx', args: ['-y', '@sentry/mcp-server@1.2'] }, secrets: [{ name: 'TOKEN' }, { name: 'HOST' }] }, notes: ['Leaves out its cwd settings.'] },
      { key: 'linear', server: { name: 'linear', runs: { kind: 'url', url: 'https://mcp.linear.example/mcp' }, secrets: [{ name: 'Authorization' }] }, notes: [] },
    ])
    const codex = tomlServers(`model = "x"\n[mcp_servers."docs"]\ncommand = "uvx"\nargs = [\n  "docs", # a remark\n  "--all",\n]\nenv = { KEY = "${K}" }\n[mcp_servers.wiki]\nurl = "https://wiki.example/mcp"\nbearer_token_env_var = "WIKI"\n`)
    expect(codex.map((one) => one.server)).toEqual([
      { name: 'docs', runs: { kind: 'command', command: 'uvx', args: ['docs', '--all'] }, secrets: [{ name: 'KEY' }] },
      { name: 'wiki', runs: { kind: 'url', url: 'https://wiki.example/mcp' }, secrets: [{ name: 'Authorization' }] },
    ])
  })

  it('never give away a key, wherever it stands', () => {
    const args = [
      ['--api-key', 'hunter2'], ['--token=hunter2'], ['-H', 'X-Api-Key:hunter2'], ['--header', 'Authorization: Basic hunter2'], ['postgres://me:hunter2@db.example/x'], ['DB_PASSWORD=hunter2'],
      ['docker', '-e', 'GITHUB_TOKEN=hunter2', 'image'], [K], [`--config=${K}`], [`sk-ant-${K}`], ['3f2b8c1e-9a4d-4e6f-8b7a-1c2d3e4f5a6b'], ['https://x.example/?q=1', `https://x.example/${K}/y`],
    ]
    const urls = [`https://x.example/s/${K}/mcp`, 'https://me:hunter2@x.example/mcp', 'https://x.example/mcp?api_key=hunter2', `https://x.example/mcp?id=${K}`, 'https://x.example/mcp#hunter2']
    const found = servers({ ...Object.fromEntries(args.map((one, at) => [`a${at}`, { command: 'run', args: one }])), ...Object.fromEntries(urls.map((url, at) => [`u${at}`, { url }])), c: { command: `run --key ${K}` } })
    expect(found).toHaveLength(args.length + urls.length + 1)
    const said = JSON.stringify(found)
    for (const secret of ['hunter2', K, '3f2b8c1e']) expect(said).not.toContain(secret)
    expect(found[6]!.server).toEqual({ name: 'a6', runs: { kind: 'command', command: 'run', args: ['docker', '-e', 'GITHUB_TOKEN', 'image'] }, secrets: [{ name: 'GITHUB_TOKEN' }] })
    expect(found.find((one) => one.key === 'u0')!.why).toMatch(/address holds a key/)
    expect(found.find((one) => one.key === 'u2')!.server!.runs).toEqual({ kind: 'url', url: 'https://x.example/mcp' })
  })

  it('keep what is no key', () => {
    for (const text of ['-y', '@modelcontextprotocol/server-sequential-thinking@2025.12.1', 'mcp-auth:latest', 'ghcr.io/github/github-mcp-server:v0.24', '/home/sam/code/a-very-long-folder-name-for-2026/server.js', 'Authorization:${AUTH}', '--header=x', 'https://mcp.example.com/v2/mcp?region=eu']) expect(holdsKey(text), text).toBe(false)
    expect(servers({ a: { command: 'npx', args: ['mcp-remote', 'https://a.example', '--header', 'Authorization:${AUTH}', '--token', '${T}'] } })[0]!.notes).toEqual([])
  })

  it('say why one cannot be added, and break on nothing', () => {
    expect(servers({ '…': { command: 'x' }, s: { type: 'sse', url: 'https://x.example' }, n: {}, b: { command: 'x', url: 'https://x' }, f: { url: 'file:///x' }, z: null, l: { command: 'x', args: 'y' } }).map((one) => [!!one.server, !!one.why])).toEqual(Array(7).fill([false, true]))
    expect([jsonServers('{'), jsonServers('[]'), tomlServers('= ='), tomlServers('mcp_servers = 3')]).toEqual([[], [], [], []])
  })
})

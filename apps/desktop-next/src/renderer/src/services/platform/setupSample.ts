import type { SetupFound } from '@shared/contract/setup'

/** What the browser build on the fake "finds": there is no computer to read. */
export const sample = (project?: string): SetupFound[] => [
  { key: 'a', source: 'Claude Code', project: false, kind: 'skill', name: 'changelog-draft', origin: '~/.claude/skills/changelog-draft/SKILL.md', content: '---\nname: changelog-draft\ndescription: Write the release notes\n---\n\nRead the log.\n', notes: [], picked: true },
  { key: 'b', source: 'Claude Code', project: false, kind: 'instructions', name: 'CLAUDE.md', origin: '~/.claude/CLAUDE.md', content: 'Keep answers short.', notes: [], picked: true },
  { key: 'c', source: 'Cursor', project: !!project, kind: 'mcp', name: 'sentry', origin: '~/.cursor/mcp.json', content: '', notes: [], picked: false, server: { name: 'sentry', runs: { kind: 'command', command: 'npx', args: ['-y', '@sentry/mcp-server', '--host', 'sentry.example.com'] }, secrets: [{ name: 'SENTRY_ACCESS_TOKEN' }] } },
  { key: 'd', source: 'Claude Code', project: false, kind: 'mcp', name: 'linear', origin: '~/.claude.json', content: '', notes: [], picked: false, server: { name: 'linear', runs: { kind: 'url', url: 'https://mcp.linear.example/mcp' }, secrets: [{ name: 'Authorization' }] } },
  { key: 'e', source: 'Codex', project: false, kind: 'mcp', name: 'notes', origin: '~/.codex/config.toml', content: '', notes: ['Leaves out 1 argument that looked like a key. Add it back in MCP servers.'], picked: false, cut: true, server: { name: 'notes', runs: { kind: 'command', command: 'uvx', args: ['team-notes'] }, secrets: [] } },
  { key: 'f', source: 'Codex', project: false, kind: 'mcp', name: 'automations', origin: '~/.codex/config.toml', content: '', notes: [], picked: false, why: 'Its address holds a key. Add it by hand in MCP servers' },
]

import { mkdir, mkdtemp, readFile, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { scanSetup } from './setupScan'

const put = async (root: string, path: string, content: string) => {
  await mkdir(join(root, path, '..'), { recursive: true })
  await writeFile(join(root, path), content)
}

describe('Import settings', () => {
  it('finds skills, instructions and server names, and never a server value', async () => {
    const home = await mkdtemp(join(tmpdir(), 'setup-'))
    await put(home, '.claude/skills/Review Notes/SKILL.md', '---\ndescription: Check: the diff\nmodel: opus\n---\n\nRead it.\n')
    await put(home, '.claude/CLAUDE.md', 'Be brief.\n')
    await put(home, '.claude.json', JSON.stringify({ mcpServers: { sentry: { command: 'npx', env: { TOKEN: 'sk-secret' } } } }))
    await put(home, '.codex/config.toml', '[mcp_servers.linear]\nurl = "https://x.example"\n[mcp_servers.linear.http_headers]\nKEY = "sk-other"\n')
    const before = await readFile(join(home, '.claude.json'), 'utf8')
    const found = await scanSetup(home)
    expect(await readFile(join(home, '.claude.json'), 'utf8')).toBe(before)
    expect(found.map((f) => [f.source, f.kind, f.name])).toEqual([
      ['Claude Code', 'skill', 'review-notes'],
      ['Claude Code', 'instructions', 'CLAUDE.md'],
      ['Claude Code', 'mcp', 'sentry'],
      ['Codex', 'mcp', 'linear'],
    ])
    expect(found[0]!.content).toContain('description: "Check: the diff"')
    expect(found[0]!.notes).toEqual(['Leaves out its model settings.'])
    expect(found[0]!.origin).toBe('~/.claude/skills/Review Notes/SKILL.md')
    // A server is never picked for the person.
    expect(found.slice(2).map((f) => [f.picked, f.server?.secrets])).toEqual([[false, [{ name: 'TOKEN' }]], [false, [{ name: 'KEY' }]]])
    expect(JSON.stringify(found)).not.toContain('sk-')
  })
})

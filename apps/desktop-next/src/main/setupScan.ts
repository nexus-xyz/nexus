// "Bring your setup": what Claude Code, Cursor and Codex keep on this computer, as GPUI's crates/nexus-importers reads
// it. Reading only. What an MCP server's file holds beside its command goes through setupServers.ts: no value leaves this process.
import { readdir, readFile, stat } from 'node:fs/promises'
import { basename, join, sep } from 'node:path'
import type { SetupFound } from '../shared/contract/setup'
import { jsonServers, type Read, tomlServers } from './setupServers'

const MAX_BYTES = 1024 * 1024
/** Claude Code keeps every project's history in the file that has its servers. */
const MAX_STATE = 32 * 1024 * 1024

async function text(path: string, max = MAX_BYTES) {
  try {
    const meta = await stat(path)
    return meta.isFile() && meta.size <= max ? await readFile(path, 'utf8') : ''
  } catch {
    return ''
  }
}
async function entries(dir: string) {
  try {
    return (await readdir(dir)).sort().map((name) => join(dir, name))
  } catch {
    return []
  }
}
async function files(dir: string, extensions: string[], depth = 0): Promise<string[]> {
  if (depth > 4) return []
  const out: string[] = []
  for (const path of await entries(dir)) {
    if (await stat(path).then((s) => s.isDirectory(), () => false)) out.push(...(await files(path, extensions, depth + 1)))
    else if (extensions.some((ext) => path.endsWith(ext))) out.push(path)
  }
  return out
}

function frontMatter(source: string) {
  const match = /^---\r?\n([\s\S]*?)\r?\n---[^\n]*\n?/.exec(source)
  const pairs = new Map<string, string>()
  for (const line of match?.[1]?.split(/\r?\n/) ?? []) {
    const at = line.indexOf(':')
    if (at > 0 && !/^[\s-]/.test(line)) pairs.set(line.slice(0, at).trim(), line.slice(at + 1).trim().replace(/^(["'])(.*)\1$/, '$2'))
  }
  return { pairs, body: match ? source.slice(match[0].length) : source }
}
const skillName = (raw: string) => raw.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+/, '').slice(0, 64).replace(/-+$/, '')

/** One SKILL.md with a `name` and a `description`: what a skill, command, subagent or prompt becomes. */
function draft(source: string, fallback: string, what: string) {
  const { pairs, body } = frontMatter(source)
  const name = skillName(pairs.get('name') ?? '') || skillName(fallback)
  if (!name) return null
  const first = body.split('\n').map((line) => line.trim()).find((line) => line && !line.startsWith('#') && !line.startsWith('```'))
  const description = (pairs.get('description') || first || `Imported ${what}.`).slice(0, 1024).replace(/[\r\n]+/g, ' ')
  const plain = !description.includes(': ') && !description.includes(' #') && !/^[!&*[\]{}|>'"%@`#,?:-]/.test(description)
  const dropped = [...pairs.keys()].filter((key) => key !== 'name' && key !== 'description')
  return {
    name,
    content: `---\nname: ${name}\ndescription: ${plain ? description : JSON.stringify(description)}\n---\n\n${body.replace(/^\n+/, '')}`,
    notes: dropped.length ? [`Leaves out its ${dropped.join(', ')} settings.`] : [],
  }
}

export async function scanSetup(home: string, project?: string): Promise<SetupFound[]> {
  const out: SetupFound[] = []
  const show = (path: string) => (path.startsWith(home + sep) ? `~${path.slice(home.length)}` : path)

  const add = (source: SetupFound['source'], inProject: boolean, kind: SetupFound['kind'], path: string, name: string, content: string, notes: string[] = [], picked = true) =>
    out.push({ key: path, source, project: inProject, kind, name, origin: show(path), content, notes, picked })
  const skills = async (source: SetupFound['source'], inProject: boolean, dir: string) => {
    for (const folder of await entries(dir)) {
      const path = join(folder, 'SKILL.md')
      const read = await text(path)
      const made = read.trim() ? draft(read, basename(folder), 'skill') : null
      if (made) add(source, inProject, 'skill', path, made.name, made.content, made.notes)
    }
  }
  const prompts = async (source: SetupFound['source'], inProject: boolean, dir: string, what: string) => {
    for (const path of await files(dir, ['.md'])) {
      const read = await text(path)
      const made = read.trim() ? draft(read, basename(path, '.md'), what) : null
      if (made) add(source, inProject, 'skill', path, made.name, made.content, [`A ${what}, added as a skill.`, ...made.notes])
    }
  }
  const instructions = async (source: SetupFound['source'], inProject: boolean, path: string, picked: boolean) => {
    const read = await text(path)
    if (read.trim()) add(source, inProject, 'instructions', path, basename(path), read, picked ? [] : ["The repository's own file. Agents already use it from there."], picked)
  }
  const servers = (source: SetupFound['source'], inProject: boolean, path: string, found: Read[]) => {
    for (const { key, server, why, cut, notes } of found) {
      out.push({ key: `${path}#${key}`, source, project: inProject, kind: 'mcp', name: server?.name ?? key, origin: show(path), content: '', notes, picked: false, ...(server && { server }), ...(why && { why }), ...(cut && { cut }) })
    }
  }

  const claude = join(home, '.claude')
  await skills('Claude Code', false, join(claude, 'skills'))
  await prompts('Claude Code', false, join(claude, 'commands'), 'Claude Code command')
  await prompts('Claude Code', false, join(claude, 'agents'), 'Claude Code subagent')
  await instructions('Claude Code', false, join(claude, 'CLAUDE.md'), true)
  servers('Claude Code', false, join(claude, 'settings.json'), jsonServers(await text(join(claude, 'settings.json'))))
  const state = await text(join(home, '.claude.json'), MAX_STATE)
  servers('Claude Code', false, join(home, '.claude.json'), jsonServers(state))
  if (project) {
    const dir = join(project, '.claude')
    await skills('Claude Code', true, join(dir, 'skills'))
    await prompts('Claude Code', true, join(dir, 'commands'), 'Claude Code command')
    await prompts('Claude Code', true, join(dir, 'agents'), 'Claude Code subagent')
    await instructions('Claude Code', true, join(project, 'CLAUDE.md'), false)
    await instructions('Claude Code', true, join(dir, 'CLAUDE.md'), false)
    servers('Claude Code', true, join(project, '.mcp.json'), jsonServers(await text(join(project, '.mcp.json'))))
    servers('Claude Code', true, join(home, '.claude.json'), jsonServers(state, (json) => (json.projects as Record<string, { mcpServers?: unknown }> | undefined)?.[project]?.mcpServers))
  }

  const cursor = join(home, '.cursor', 'mcp.json')
  servers('Cursor', false, cursor, jsonServers(await text(cursor)))
  if (project) {
    for (const path of await files(join(project, '.cursor', 'rules'), ['.mdc', '.md'])) {
      const read = frontMatter(await text(path)).body
      if (read.trim()) add('Cursor', true, 'instructions', path, basename(path), read)
    }
    await instructions('Cursor', true, join(project, '.cursorrules'), true)
    const mcp = join(project, '.cursor', 'mcp.json')
    servers('Cursor', true, mcp, jsonServers(await text(mcp)))
  }

  const codex = join(home, '.codex')
  await skills('Codex', false, join(codex, 'skills'))
  await prompts('Codex', false, join(codex, 'prompts'), 'Codex prompt')
  await instructions('Codex', false, join(codex, 'AGENTS.md'), true)
  servers('Codex', false, join(codex, 'config.toml'), tomlServers(await text(join(codex, 'config.toml'))))
  if (project) await instructions('Codex', true, join(project, 'AGENTS.md'), false)
  return out
}

import { open, readdir, stat } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { homedir } from 'node:os'
import { basename, join } from 'node:path'
import type { DesktopData, OtherConversation } from '@shared/contract'
import { workFolders } from './paths'
import { foldersNow, ownSettingsPath, readSettings, settingsPath } from './settings'

// The Nexus app's settings.json and the conversations other agents keep, read for Settings (shared/contract/computer.ts).

type Obj = Record<string, unknown>
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null ? (v as Obj) : {})
const list = (v: unknown): Obj[] => (Array.isArray(v) ? v.map(obj) : [])
const str = (v: unknown) => (typeof v === 'string' ? v : '')
const strings = (v: unknown) => (Array.isArray(v) ? v.filter((one): one is string => typeof one === 'string') : [])

export function readDesktopData(): DesktopData {
  const s = readSettings() as Obj
  const cleanup = obj(s.worktreeCleanup)
  const folders = foldersNow(s)
  return {
    settingsPath: [settingsPath(), ownSettingsPath()].find((path) => existsSync(path)) ?? '',
    hooks: list(s.hooks).map((h) => ({ event: str(h.event), command: str(h.command), timeoutSecs: typeof h.timeoutSecs === 'number' ? h.timeoutSecs : null })),
    mcpServers: list(s.mcpServers).map((m) => ({ name: str(m.name), enabled: m.enabled !== false, command: str(m.command), args: strings(m.args), url: str(m.url).replace(/\/\/[^/@]*@/, '//'), secretNames: strings(m.secrets) })),
    worktreesDir: folders.worktrees,
    reviewsDir: folders.reviews,
    usualFolders: workFolders(),
    branchPrefix: str(s.branchPrefix),
    cleanup: { merged: cleanup.merged === true, archived: cleanup.archived === true, idleDays: typeof cleanup.idleDays === 'number' && cleanup.idleDays > 0 ? cleanup.idleDays : null },
    historyOn: s.localSessionHistory === true,
    outsideAccess: s.outsideAccess === true,
    gateways: list(s.gateways).map((g) => ({ url: str(g.url), org: str(g.org) })),
    servers: list(s.machines)
      .filter((m) => m.kind === 'ssh')
      .map((m) => ({ name: str(m.name), ssh: str(m.ssh) })),
  }
}

const SHOWN = 100

/** The person, or their organization, may have this off: the page asks only when it is on. Claude Code keeps `~/.claude/projects/<folder>/<id>.jsonl`, Codex `~/.codex/sessions/<y>/<m>/<d>/*.jsonl`. */
export async function history(): Promise<OtherConversation[]> {
  const claude = process.env.CLAUDE_CONFIG_DIR ?? join(homedir(), '.claude')
  const codex = process.env.CODEX_HOME ?? join(homedir(), '.codex')
  const files = [...(await jsonl(join(claude, 'projects'), 1)).map((path) => ({ agent: 'claude' as const, path })), ...(await jsonl(join(codex, 'sessions'), 3)).map((path) => ({ agent: 'codex' as const, path }))]
  const dated = await Promise.all(files.map(async (file) => ({ ...file, at: await stat(file.path).then((s) => s.mtimeMs, () => 0) })))
  const newest = dated.sort((a, b) => b.at - a.at).slice(0, SHOWN)
  return Promise.all(
    newest.map(async ({ agent, path, at }) => {
      const { title, folder } = await head(path)
      return { agent, at, id: basename(path, '.jsonl'), title, folder }
    }),
  )
}

async function jsonl(folder: string, depth: number): Promise<string[]> {
  const entries = await readdir(folder, { withFileTypes: true }).catch(() => [])
  const found = await Promise.all(
    entries.map((entry) => (entry.isDirectory() && depth > 0 ? jsonl(join(folder, entry.name), depth - 1) : Promise.resolve(entry.isFile() && entry.name.endsWith('.jsonl') ? [join(folder, entry.name)] : []))),
  )
  return found.flat()
}

/** The folder and the first thing the person asked, from the start of a conversation's file. */
async function head(path: string): Promise<{ title: string; folder: string }> {
  let title = ''
  let folder = ''
  const file = await open(path, 'r').catch(() => undefined)
  if (!file) return { title, folder }
  try {
    const buffer = Buffer.alloc(64 * 1024)
    const { bytesRead } = await file.read(buffer, 0, buffer.length, 0)
    for (const line of buffer.subarray(0, bytesRead).toString().split('\n')) {
      let row: Obj
      try {
        row = obj(JSON.parse(line))
      } catch {
        continue
      }
      const payload = obj(row.payload)
      folder ||= str(row.cwd) || str(payload.cwd)
      const message = obj(row.message ?? (payload.type === 'message' ? payload : undefined))
      if (!title && message.role === 'user') {
        const text = typeof message.content === 'string' ? message.content : str(list(message.content).find((part) => typeof part.text === 'string')?.text)
        // What the app itself puts in starts with a tag.
        if (text && !text.startsWith('<')) title = text.split('\n')[0]!.slice(0, 120)
      }
      if (title && folder) break
    }
  } finally {
    await file.close()
  }
  return { title, folder }
}

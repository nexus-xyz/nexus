// The folder that a sub-agent works in, and its steps' paths said from there. An agent in a worktree under a scratch
// folder names the same 90 letters before each file: "Read agents/claude/profile.ts" says what it read.

const QUOTED = /^\s*cd\s+(?:"([^"]+)"|'([^']+)'|([^\s;&|]+))\s*(?:&&|;|$)/

/** A full path: `/…`, `~/…` or `C:\…`. */
const full = (path: string) => /^(\/|~\/|[A-Za-z]:[\\/])/.test(path)

/** The folder of the first of `commands` that goes to one with `cd`. Absent: none does, or it goes to a relative one. */
export function folderOf(commands: readonly string[]): string | undefined {
  for (const command of commands) {
    const found = QUOTED.exec(command)
    const path = found && (found[1] ?? found[2] ?? found[3])!
    if (path && full(path)) return path.length > 1 ? path.replace(/[\\/]+$/, '') : path
  }
  return undefined
}

const escaped = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

/**
 * `text` said from `folder`: a `cd` to it at the start goes, a path in it loses the folder, and the folder itself is
 * `.`. A path that only starts with the same letters (`/repo-old` beside `/repo`) stays whole.
 */
export function shortIn(text: string, folder: string | undefined): string {
  if (!folder || folder === '/' || !text.includes(folder)) return text
  const at = escaped(folder)
  return text
    .replace(new RegExp(`^\\s*cd\\s+(["']?)${at}[\\\\/]?\\1\\s*(?:&&|;)\\s*`), '')
    .replace(new RegExp(`${at}[\\\\/]+(?=[^\\s"'])`, 'g'), '')
    .replace(new RegExp(`${at}(?=$|[\\s"';&|)])`, 'g'), '.')
}

/** A call's input with each text said from `folder`. The same object when nothing changes. */
export function shortInput(input: Record<string, unknown>, folder: string | undefined): Record<string, unknown> {
  if (!folder) return input
  let changed = false
  const out: Record<string, unknown> = {}
  for (const [key, value] of Object.entries(input)) {
    const short = typeof value === 'string' ? shortIn(value, folder) : value
    changed ||= short !== value
    out[key] = short
  }
  return changed ? out : input
}

/** A path as its folder and its name, so that the name can stand out. */
export function splitPath(path: string): { dir: string; name: string } {
  const at = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'))
  return at < 0 || at === path.length - 1 ? { dir: '', name: path } : { dir: path.slice(0, at + 1), name: path.slice(at + 1) }
}

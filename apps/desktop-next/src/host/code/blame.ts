import { spawn } from 'node:child_process'
import { basename, dirname } from 'node:path'
import type { Blame, BlameCommit } from '@shared/contract/code'
import { programPath } from './programs'

// Who wrote each line, by git on this computer. The core protocol has no word for it.

const WAIT_MS = 5_000
const MOST = 64 << 20

/** Reads `git blame --incremental`: a commit's details come with its first lines only, and the lines in any order. */
export function readBlame(output: string): Blame {
  const commits: BlameCommit[] = []
  const at = new Map<string, number>()
  const lines: number[] = []
  let span: { id: string; from: number; count: number } | undefined
  let found: BlameCommit = { author: '', time: 0, summary: '' }
  for (const line of output.split('\n')) {
    if (!span) {
      const [, id, from, count] = /^([0-9a-f]{40}|[0-9a-f]{64}) \d+ (\d+) (\d+)$/.exec(line) ?? []
      if (id) span = { id, from: Number(from) - 1, count: Number(count) }
      found = { author: '', time: 0, summary: '' }
    } else if (line.startsWith('author ')) found.author = line.slice(7)
    else if (line.startsWith('author-time ')) found.time = Number(line.slice(12)) || 0
    else if (line.startsWith('summary ')) found.summary = line.slice(8)
    else if (line.startsWith('filename ')) {
      let index = at.get(span.id)
      if (index === undefined) at.set(span.id, (index = commits.push(found) - 1))
      while (lines.length < span.from + span.count) lines.push(-1)
      lines.fill(index, span.from, span.from + span.count)
      span = undefined
    }
  }
  return { commits, lines }
}

export async function blame(file: string): Promise<Blame | null> {
  const git = await programPath('git')
  if (!git) return null
  // Nothing of the repository runs: no monitor of its own, no filter for its text, and nothing is fetched or asked.
  const args = ['-C', dirname(file), '-c', 'core.fsmonitor=false', '--literal-pathspecs', 'blame', '--incremental', '--no-textconv', 'HEAD', '--', basename(file)]
  const env = { ...process.env, GIT_TERMINAL_PROMPT: '0', GIT_OPTIONAL_LOCKS: '0', GIT_NO_LAZY_FETCH: '1', LC_ALL: 'C' }
  return new Promise((resolve) => {
    const child = spawn(git, args, { env, windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'], timeout: WAIT_MS })
    const parts: Buffer[] = []
    let size = 0
    child.stdout.on('data', (part: Buffer) => {
      size += part.length
      if (size > MOST) child.kill()
      else parts.push(part)
    })
    child.on('error', () => resolve(null))
    child.on('close', (code) => resolve(code === 0 ? readBlame(Buffer.concat(parts).toString()) : null))
  })
}

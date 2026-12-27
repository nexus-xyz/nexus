import { spawn } from 'node:child_process'
import { open } from 'node:fs/promises'
import type { ProjectPage } from '@shared/contract'
import type { ChangeStatus } from '@shared/nexus-kit/protocol/types'
import { fileIn } from '../code/place'
import { programPath } from '../code/programs'

// Reads the folder of a project that has no session yet.

const PAGE = 512 * 1024
const WAIT_MS = 10_000
const MOST = 16 << 20

export async function readPage(folder: string, path: string, from: number): Promise<ProjectPage> {
  if (!Number.isSafeInteger(from) || from < 0) throw new Error("Couldn't load this part of the file.")
  const file = await open(await fileIn(folder, path)).catch((error: NodeJS.ErrnoException) => {
    throw error.code === 'ENOENT' ? new Error('This file no longer exists.') : error
  })
  try {
    const found = await file.stat({ bigint: true })
    if (!found.isFile()) throw new Error('This is not a file.')
    const size = Number(found.size)
    const buffer = Buffer.alloc(Math.max(0, Math.min(PAGE, size - from)))
    const { bytesRead } = buffer.length ? await file.read(buffer, 0, buffer.length, from) : { bytesRead: 0 }
    const end = from + bytesRead
    return { content: buffer.subarray(0, bytesRead).toString('base64'), size, version: `${found.ino}:${found.size}:${found.mtimeNs}`, next: bytesRead && end < size ? end : null }
  } finally {
    await file.close()
  }
}

/** Reads `git status --porcelain=v1 -z`. `prefix`: where the folder is in its repository; git names files from there. */
export function readStatus(output: string, prefix = ''): { path: string; status: ChangeStatus }[] {
  const parts = output.split('\0')
  const found: { path: string; status: ChangeStatus }[] = []
  for (let at = 0; at < parts.length; at++) {
    const one = parts[at]!
    if (one.length < 4) continue
    const signs = one.slice(0, 2)
    // The name it had comes after it.
    if (/[RC]/.test(signs)) at++
    const path = one.slice(3)
    if (!path.startsWith(prefix)) continue
    const status = signs === '??' || signs.includes('A') ? 'added' : signs.includes('D') ? 'deleted' : signs.includes('R') ? 'renamed' : 'modified'
    found.push({ path: path.slice(prefix.length), status })
  }
  return found
}

async function git(folder: string, args: string[]): Promise<string | undefined> {
  const program = await programPath('git')
  if (!program) return undefined
  const env = { ...process.env, GIT_TERMINAL_PROMPT: '0', GIT_OPTIONAL_LOCKS: '0', GIT_NO_LAZY_FETCH: '1', LC_ALL: 'C' }
  return new Promise((resolve) => {
    const child = spawn(program, ['-C', folder, '-c', 'core.fsmonitor=false', ...args], { env, windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'], timeout: WAIT_MS })
    const parts: Buffer[] = []
    let size = 0
    child.stdout.on('data', (part: Buffer) => ((size += part.length) > MOST ? void child.kill() : void parts.push(part)))
    child.on('error', () => resolve(undefined))
    child.on('close', (code) => resolve(code === 0 ? Buffer.concat(parts).toString() : undefined))
  })
}

/** What is not committed. Nothing for a folder without git. */
export async function changesIn(folder: string) {
  const prefix = await git(folder, ['rev-parse', '--show-prefix'])
  if (prefix === undefined) return []
  const output = await git(folder, ['status', '--porcelain=v1', '-z', '--untracked-files=all', '--ignore-submodules=all', '--', '.'])
  return readStatus(output ?? '', prefix.trimEnd())
}

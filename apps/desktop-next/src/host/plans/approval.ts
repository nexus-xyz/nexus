import { type ChildProcess, spawn } from 'node:child_process'
import { chmodSync, existsSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { personPath, programPath } from '../code/programs'
import { log } from '../log'
import { configDir } from '../paths'
import { type PlanToken, tokenIn, withoutTokens } from '@shared/planToken'

// `claude setup-token`, run by Nexus (after nexus-workbench's cloud_approval.rs). It shows its sign-in only in a
// terminal, so it gets one from a program of the system: `expect` on a Mac, `script` on Linux. It opens the person's
// browser itself, serves the callback, and prints the token on the screen that only this process reads.

const DEADLINE_MS = 10 * 60_000
const HOSTS = ['claude.com', 'claude.ai']
/** Wide enough that no line wraps, the token included. */
const RUN = 'stty rows 50 cols 1000 2>/dev/null; exec "$NEXUS_APPROVAL_PROGRAM" setup-token'
/** More than the approval ever prints. */
const MOST = 400_000

export type Ended =
  | { kind: 'approved'; token: PlanToken }
  | { kind: 'declined' | 'late' | 'cancelled' }
  /** `why`: Claude's last line, without a token. */
  | { kind: 'failed'; why: string }
  /** Nothing here gives a program a terminal. */
  | { kind: 'no-terminal' }
  | { kind: 'no-claude' }

export interface Approval {
  ended: Promise<Ended>
  cancel(): void
}

/** The program that gives a terminal, and its arguments. Undefined: there is none (Windows). */
export function terminal(platform = process.platform, exists = existsSync): [string, string[]] | undefined {
  const expect = '/usr/bin/expect'
  // For the checks of a computer that has none.
  if (process.env.NEXUS_ELECTRON_NO_TERMINAL) return undefined
  if (platform === 'darwin' && exists(expect)) return [expect, ['-c', 'set timeout -1; spawn -noecho /bin/sh -c $env(NEXUS_APPROVAL_RUN); expect eof']]
  const script = ['/usr/bin/script', '/bin/script'].find((path) => platform === 'linux' && exists(path))
  return script ? [script, ['-qfec', RUN, '/dev/null']] : undefined
}

/** What Claude gets from our environment: nothing that names another account, or that pays elsewhere. */
export const approvalEnv = (env: NodeJS.ProcessEnv): NodeJS.ProcessEnv =>
  Object.fromEntries(Object.entries(env).filter(([name]) => !/^(NEXUS_|ELECTRON_|npm_|ANTHROPIC_|CLAUDE|AWS_|GOOGLE_|INIT_CWD$)/i.test(name)))

/** Claude Code on this computer. */
export async function claudeProgram(): Promise<string | undefined> {
  const found = await programPath('claude')
  if (found) return found
  const usual = [join(homedir(), '.local', 'bin'), join(homedir(), '.claude', 'local'), '/opt/homebrew/bin', '/usr/local/bin']
  return programPath('claude', usual.join(':'))
}

/** Each approval works in a folder of its own in here. Only this person can enter it. */
const approvals = () => join(configDir(), 'approvals')
function newFolder(): string {
  mkdirSync(approvals(), { recursive: true, mode: 0o700 })
  // One that was there keeps its mode.
  chmodSync(approvals(), 0o700)
  return mkdtempSync(join(approvals(), 'nexus-approval-'))
}
const remove = (folder: string) => rmSync(folder, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 })
/** At the start of the app, before any approval: what a crash left. */
export function dropApprovals() {
  try {
    remove(approvals())
  } catch {
    log('warn', 'an old approval folder could not be removed')
  }
}

export function approve(program: string, onLink: (link: string) => void, { deadline = DEADLINE_MS, inside = terminal() } = {}): Approval {
  let cancel = () => {}
  let cancelled = false
  const ended = (async (): Promise<Ended> => {
    if (!inside) return { kind: 'no-terminal' }
    const path = await personPath()
    if (cancelled) return { kind: 'cancelled' }
    // A folder of its own, gone after: the person's own sign-in of Claude Code is neither read nor changed.
    const folder = newFolder()
    const env = { ...approvalEnv(process.env), PATH: path, SHELL: '/bin/sh', TERM: 'xterm-256color', CLAUDE_CONFIG_DIR: folder, NEXUS_APPROVAL_PROGRAM: program, NEXUS_APPROVAL_RUN: RUN }
    try {
      return await new Promise<Ended>((resolve) => {
        const child: ChildProcess = spawn(inside[0], inside[1], { cwd: folder, env, stdio: ['pipe', 'pipe', 'ignore'], detached: true })
        let screen = ''
        let linked = false
        let over = false
        const end = (how: Ended) => {
          if (over) return
          over = true
          clearTimeout(timer)
          screen = ''
          stop(child)
          resolve(how)
        }
        const timer = setTimeout(() => end({ kind: 'late' }), deadline)
        cancel = () => end({ kind: 'cancelled' })
        child.stdin!.on('error', () => {})
        child.stdout!.setEncoding('utf8')
        child.stdout!.on('data', (part: string) => {
          if (over) return
          screen = (screen + part).slice(-MOST)
          const text = plain(screen)
          // A token at the very end of what came may go on in the next part.
          const token = tokenIn(text)
          if (token && !text.endsWith(token.reveal())) return end({ kind: 'approved', token })
          const link = linked ? undefined : linkIn(text)
          if (link) {
            linked = true
            onLink(link)
          }
        })
        child.on('error', () => end({ kind: 'failed', why: '' }))
        child.on('close', () => end(over ? { kind: 'cancelled' } : howItEnded(plain(screen))))
      })
    } finally {
      remove(folder)
    }
  })()
  return {
    ended,
    cancel() {
      cancelled = true
      cancel()
    },
  }
}

/** Ends the terminal's program, and with its terminal also Claude. */
function stop(child: ChildProcess) {
  if (child.exitCode !== null || child.signalCode !== null) return
  child.kill('SIGTERM')
  setTimeout(() => child.exitCode === null && child.signalCode === null && child.kill('SIGKILL'), 2_000).unref()
}

export function howItEnded(text: string): Ended {
  const token = tokenIn(text)
  if (token) return { kind: 'approved', token }
  // Not a bare "denied": "permission denied" is this computer's, not the person's answer.
  if (/access[_ ]denied|declined|denied by the user/i.test(text)) return { kind: 'declined' }
  const last = text.split('\n').map((line) => line.trim()).filter(Boolean).at(-1) ?? ''
  return { kind: 'failed', why: withoutTokens(last).slice(0, 200) }
}

/** The first https page on Claude's own sign-in hosts. No other page is ever offered. */
export function linkIn(text: string): string | undefined {
  // The last word may still grow.
  const words = text.split(/\s+/).slice(0, -1)
  return words.find((word) => {
    if (!word.startsWith('https://') || !word.includes('oauth')) return false
    try {
      const { hostname, username, password } = new URL(word)
      return !username && !password && HOSTS.some((host) => hostname === host || hostname.endsWith(`.${host}`))
    } catch {
      return false
    }
  })
}

/** What a terminal showed, with each escape as a space. Lines stay. */
export const plain = (screen: string) =>
  screen
    // eslint-disable-next-line no-control-regex
    .replace(/\u001b(?:\[[^@-~]*[@-~]|\][^\u0007\u001b]*(?:\u0007|\u001b\\)?|[^[\]])/g, ' ')
    .replace(/\r\n?/g, '\n')
    // eslint-disable-next-line no-control-regex
    .replace(/[\u0000-\u0009\u000b-\u001f\u007f]/g, ' ')

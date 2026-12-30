import { execFile, spawn } from 'node:child_process'
import { readFile, stat } from 'node:fs/promises'
import { join, parse } from 'node:path'
import type { LatexProblem, LatexTrouble } from '@shared/contract/latex'
import { cacheFor } from './cache'
import type { Guard } from './guard'
import type { Packages } from './packages'
import { ProblemReader } from './problems'
import type { Tree } from './tree'

export interface RunRequest {
  program: string
  args: string[]
  tree: Tree
  cwd: string
  env: NodeJS.ProcessEnv
  may: { read: string[]; write: string[]; network: boolean }
  onLine(line: string, stdout: boolean): void
  signal: AbortSignal
}

export interface RunEnd { code: number | null; why: 'ended' | 'aborted' | 'too-long' | 'too-big'; ms: number }

function memory(pid: number, over: () => void) {
  const windows = process.platform === 'win32'
  const command = windows ? join(process.env.SystemRoot!, 'System32', 'tasklist.exe') : '/bin/ps'
  const args = windows ? ['/fi', 'PID eq ' + pid, '/fo', 'csv', '/nh'] : ['-o', 'rss=', '-p', String(pid)]
  execFile(command, args, { windowsHide: true, timeout: 900 }, (error, output) => {
    if (error) return
    const kb = windows ? output.trim().split('","').at(-1)?.replace(/\D/g, '') : output
    if (Number(kb) > 2 * 1024 * 1024) over()
  })
}

export async function run(request: RunRequest, guard: Guard): Promise<RunEnd> {
  const { program, args, signal, cwd, tree, may } = request
  if (signal.aborted) return { code: null, why: 'aborted', ms: 0 }
  const [file, ...argv] = guard.wrap([program, ...args, tree.main], may)
  const env: NodeJS.ProcessEnv = {}
  for (const [key, value] of Object.entries(process.env)) {
    if (/^(HOME|SystemRoot|LANG|(http|https|all|no)_proxy)$/i.test(key)) env[key] = value
  }
  const start = performance.now()
  const child = spawn(file!, argv, {
    cwd, windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'],
    env: { ...env, TMPDIR: cwd, TEMP: cwd, ...request.env, PATH: '' },
  })
  let why: RunEnd['why'] = 'ended'
  function stop(reason: RunEnd['why']) {
    if (why !== 'ended') return
    why = reason
    child.kill('SIGKILL')
  }
  const abort = () => stop('aborted')
  signal.addEventListener('abort', abort, { once: true })
  const deadline = setTimeout(() => stop('too-long'), 600_000)
  const poll = setInterval(() => {
    try {
      if (child.pid) memory(child.pid, () => stop('too-big'))
    } catch {
      // A restricted host can deny the process listing itself.
      clearInterval(poll)
    }
  }, 1000)
  let bytes = 0
  for (const stream of [child.stdout, child.stderr]) {
    let tail = ''
    stream.setEncoding('utf8')
    stream.on('data', (chunk: string) => {
      if (why !== 'ended') return
      bytes += Buffer.byteLength(chunk)
      if (bytes > 8 * 1024 * 1024) return stop('too-big')
      if (!chunk.includes('\n')) {
        tail += chunk
        return
      }
      const lines = (tail + chunk).split(/\r?\n/)
      tail = lines.pop()!
      for (const line of lines) request.onLine(line, stream === child.stdout)
    })
    stream.on('end', () => {
      if (tail && why === 'ended') request.onLine(tail, stream === child.stdout)
    })
  }
  return new Promise((resolve, reject) => {
    child.once('error', reject)
    child.once('close', (code, killed) => {
      clearTimeout(deadline)
      clearInterval(poll)
      signal.removeEventListener('abort', abort)
      if (why === 'ended' && killed === 'SIGXCPU') why = 'too-long'
      if (why === 'ended' && killed === 'SIGXFSZ') why = 'too-big'
      resolve({ code, why, ms: performance.now() - start })
    })
  })
}

interface Attempt {
  packages: Packages
  guard: Guard
  tree: Tree
  cwd: string
  args: string[]
  program: string
  signal: AbortSignal
  progress(count: number): void
}

export interface Verdict {
  bibtexPanic?: boolean
  ok: boolean
  trouble?: LatexTrouble
  problems: LatexProblem[]
}

export async function compile(request: Attempt): Promise<Verdict> {
  const { packages, guard, tree, cwd, program, signal } = request
  const out = join(cwd, 'out')
  const stem = join(out, parse(tree.main).name)
  const args = ['-X', 'compile', '--untrusted', '--synctex', '--print', '--keep-logs', '--keep-intermediates',
    '-Z', 'continue-on-errors', '--outdir', out, ...request.args]
  let network = guard.needs === 'trust'
  let count = 0
  for (;;) {
    const reader = new ProblemReader(tree)
    const controller = new AbortController()
    let retry = false
    let offline = false
    let errors = false
    let bibtex = false
    let panic = false
    const { env, read, write } = await cacheFor(packages, cwd, network)
    const end = await run({
      program, args, cwd, tree, env,
      signal: AbortSignal.any([signal, controller.signal]),
      may: { read: [tree.folder, ...read], write, network },
      onLine(line, stdout) {
        if (controller.signal.aborted) return
        // Tectonic prints the TeX transcript on stdout and diagnostics on stderr.
        if (stdout && !line.startsWith('note:')) return reader.print(line)
        if (/^note: (?:Running |Rerunning )/.test(line)) bibtex = line.startsWith('note: Running BibTeX ')
        if (bibtex && /panicked at .*engine_bibtex[\\/]/.test(line)) panic = true
        if (line.startsWith('error:')) errors = true
        const event = reader.line(line)
        if (event === 'download' || event === 'offline') {
          if (!network) retry = true
          else if (event === 'offline') offline = true
          else request.progress(++count)
        }
        if (retry || offline || (event === 'pass-over' && (errors || reader.errors))) controller.abort()
      },
    }, guard)
    signal.throwIfAborted()
    if (panic && end.code === 101) return { ok: false, trouble: 'crashed', problems: [], bibtexPanic: true }
    if (retry) {
      network = true
      request.progress(0)
      continue
    }
    if (offline) return { ok: false, trouble: 'offline', problems: [] }
    if (end.why === 'too-long' || end.why === 'too-big') return { ok: false, trouble: end.why, problems: [] }
    const log = stem + '.log'
    const info = await stat(log).catch(() => null)
    const problems = await reader.done(info && info.size <= 8 * 1024 * 1024 ? await readFile(log, 'utf8').catch(() => null) : null)
    const ok = end.code === 0 && !errors && !reader.errors && !reader.trouble
    if (ok && (await stat(stem + '.pdf')).size > 500 * 1024 * 1024) return { ok: false, trouble: 'too-big', problems }
    return { ok, problems, trouble: reader.trouble ?? (!ok && !problems.length ? 'crashed' : undefined) }
  }
}

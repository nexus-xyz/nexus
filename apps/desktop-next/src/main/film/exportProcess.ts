import { execFile, spawn, type ChildProcess } from 'node:child_process'
import { constants } from 'node:fs'
import { access, lstat, mkdtemp, readFile, realpath, rm, stat, writeFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { delimiter, dirname, isAbsolute, join, resolve, sep } from 'node:path'
import { promisify, stripVTControlCharacters } from 'node:util'
import { isWay } from '@shared/film/messages'
import { ExportError } from './exportFile'

const windows = process.platform === 'win32'
const run = promisify(execFile)

/** Ignore relative PATH entries. A project cannot put its own node in the current directory. */
export async function programs(folder: string, path: string) {
  const folders = path.split(delimiter).filter(isAbsolute)
  let node: string | undefined
  for (const dir of folders) {
    const file = join(dir, windows ? 'node.exe' : 'node')
    try {
      await access(file, constants.X_OK)
      if ((await stat(file)).isFile()) {
        node = file
        break
      }
    } catch {
      // A stale PATH entry does not hide a later installation.
    }
  }
  if (!node) throw new ExportError('Ask the person to put Node.js on PATH and restart Nexus before exporting.')
  try {
    const manifest = createRequire(join(folder, 'package.json')).resolve('@remotion/cli/package.json')
    const info = await stat(manifest)
    if (!info.isFile() || info.size > 1_000_000) throw new Error()
    const { bin } = JSON.parse(await readFile(manifest, 'utf8'))
    const entry = typeof bin === 'string' ? bin : bin?.remotion
    if (typeof entry !== 'string' || !/\.[cm]?js$/.test(entry)) throw new Error()
    const cli = resolve(dirname(manifest), entry)
    if (!cli.startsWith(dirname(manifest) + sep) || !(await stat(cli)).isFile()) throw new Error()
    return { node, cli, path: folders.join(delimiter) }
  } catch {
    throw new ExportError('Ask the person to install @remotion/cli in this project before exporting.')
  }
}

export async function entryArgs(folder: string, entry: string | undefined, composition: string) {
  const inspect = (file: string) => lstat(file).catch((error: NodeJS.ErrnoException) => {
    if (error.code !== 'ENOENT') throw error
    return null
  })
  if (entry === undefined) {
    // The CLI treats an existing path in the first argument as an entry point.
    if (await inspect(join(folder, composition)))
      throw new ExportError('Choose an explicit entry file because the composition name matches a project path.')
    return []
  }
  if (entry && isWay(entry)) {
    const file = join(folder, entry)
    if ((await inspect(file))?.isFile() && await realpath(file) === file) return [file]
  }
  throw new ExportError('Choose an entry file inside the project without links.')
}

function environment(path: string): NodeJS.ProcessEnv {
  const env: NodeJS.ProcessEnv = { PATH: path }
  for (const key of ['HOME', 'TMPDIR', 'TEMP', 'TMP', 'LANG', 'LC_ALL', 'LC_CTYPE', 'SystemRoot', 'USERPROFILE']) {
    if (process.env[key]) env[key] = process.env[key]
  }
  return env
}

function kill(pid: number) {
  try {
    process.kill(pid, 'SIGKILL')
  } catch {
    // The process may have ended while we looked for its children.
  }
}

// Windows keeps the original parent PID after exit. Limit matches to the life of this CLI in case of PID reuse.
export function childrenOf(rows: string, pid: number, started: number, ended: number) {
  const children: number[] = []
  for (const row of rows.trim().split(/\r?\n/)) {
    const [id, parent, born] = row.trim().split(/\s+/).map(Number)
    if (parent === pid && id && Number.isSafeInteger(id) && id > 0 && born && born >= started && born <= ended)
      children.push(id)
  }
  return children
}

async function windowsChildren(system: string, pid: number, started: number, ended: number) {
  const folder = await mkdtemp(join(tmpdir(), 'video-tree-'))
  try {
    const script = join(folder, 'children.js')
    await writeFile(script, `
      var clock = new ActiveXObject('WbemScripting.SWbemDateTime')
      var query = 'SELECT ProcessId, ParentProcessId, CreationDate FROM Win32_Process WHERE ParentProcessId = ' + WScript.Arguments(0)
      var rows = new Enumerator(GetObject('winmgmts:').ExecQuery(query))
      for (; !rows.atEnd(); rows.moveNext()) {
        var child = rows.item()
        if (!child.CreationDate) continue
        clock.Value = child.CreationDate
        WScript.Echo(child.ProcessId + ' ' + child.ParentProcessId + ' ' + Math.floor(Number(clock.GetFileTime()) / 10000 - 11644473600000))
      }
    `, { flag: 'wx' })
    const { stdout } = await run(join(system, 'cscript.exe'), ['//B', '//NoLogo', script, String(pid)], {
      windowsHide: true, timeout: 1500, cwd: folder,
    })
    return childrenOf(stdout, pid, started, ended)
  } finally {
    await rm(folder, { recursive: true, force: true })
  }
}

async function endTree(child: ChildProcess, started: number, ended: number | undefined) {
  const pid = child.pid
  if (!pid) return
  const exited = () => child.exitCode !== null || child.signalCode !== null
  if (windows) {
    const system = join(process.env.SystemRoot ?? 'C:\\Windows', 'System32')
    const roots = ended ? await windowsChildren(system, pid, started, ended).catch(() => []) : [pid]
    if (!roots.length) return
    const args = roots.flatMap((id) => ['/PID', String(id)])
    await run(join(system, 'taskkill.exe'), [...args, '/T', '/F'], { windowsHide: true, timeout: 2000 })
      .catch(() => { if (!exited()) child.kill() })
    return
  }
  // A dead leader's PID may be reused. Its group still belongs to this render while descendants hold the pipe.
  if (exited()) return kill(-pid)
  // Remotion starts Chrome in a separate process group. Find that group before its parent exits.
  const parents = new Map<number, number[]>()
  try {
    const { stdout } = await run('/bin/ps', ['-axo', 'pid=,ppid='], { timeout: 2000, maxBuffer: 4_000_000 })
    for (const line of stdout.trim().split('\n')) {
      const [id, parent] = line.trim().split(/\s+/).map(Number)
      if (!id || !parent) continue
      if (!parents.has(parent)) parents.set(parent, [])
      parents.get(parent)!.push(id)
    }
  } catch {
    // Some restricted systems allow signals only to our own process group.
  }
  const tree = [pid]
  for (const parent of tree) tree.push(...parents.get(parent) ?? [])
  for (const id of tree.reverse()) {
    kill(-id)
    if (id !== pid || !exited()) kill(id)
  }
}

function progress(line: string) {
  const clean = stripVTControlCharacters(line.slice(-1024))
  const ratio = /(\d+)\s*(?:\/|of\b)\s*(\d+)/i.exec(clean)
  const percent = /(\d+(?:\.\d+)?)\s*%/.exec(clean)
  const part = ratio ? Number(ratio[1]) / Number(ratio[2]) : percent ? Number(percent[1]) / 100 : 0
  if (!(part > 0 && part <= 1)) return 0
  if (/bundl|download|asset/i.test(clean)) return part * 0.05
  if (/encod|stitch/i.test(clean)) return 0.8 + part * 0.19
  return part * 0.8
}

export function render(
  folder: string, programs: { node: string; cli: string; path: string }, args: string[], signal: AbortSignal, update: (part: number) => void,
) {
  signal.throwIfAborted()
  const started = Date.now()
  const child = spawn(programs.node, [programs.cli, 'render', ...args], {
    cwd: folder, env: environment(programs.path), stdio: ['ignore', 'pipe', 'pipe'], detached: !windows, windowsHide: true,
  })
  let ended: number | undefined
  child.once('exit', () => { ended = Date.now() })
  let tail = ''
  for (const stream of [child.stdout, child.stderr]) {
    let rest = ''
    stream.setEncoding('utf8')
    stream.on('data', (chunk: string) => {
      if (signal.aborted) return
      const lines = (rest + chunk).split(/[\r\n]/)
      rest = lines.pop()!.slice(-1024)
      for (const line of lines) update(progress(line))
      tail = (tail + chunk).slice(-4096)
    })
    stream.once('end', () => { if (rest && !signal.aborted) update(progress(rest)) })
  }
  return new Promise<void>((done, fail) => {
    let failed = false
    const cancel = () => {
      // An inherited pipe can outlive the program. Only wait for the bounded tree cleanup.
      const stopped = endTree(child, started, ended)
      child.stdout.destroy()
      child.stderr.destroy()
      void stopped.then(() => {
        if (ended || !child.pid) return done()
        const timer = setTimeout(() => {
          child.unref()
          done()
        }, 500)
        child.once('exit', () => {
          clearTimeout(timer)
          done()
        })
      }, fail)
    }
    signal.addEventListener('abort', cancel, { once: true })
    child.once('error', () => { failed = true })
    child.once('close', (code) => {
      signal.removeEventListener('abort', cancel)
      if (signal.aborted) return
      if (!failed && code === 0) return done()
      const why = /browser|chrome|chromium/i.test(tail) ? 'the Remotion browser installation' :
        /codec|ffmpeg/i.test(tail) ? 'the video codec and FFmpeg installation' : 'the project’s Remotion render settings'
      fail(new ExportError(`Check ${why}, then retry the export.`))
    })
  })
}

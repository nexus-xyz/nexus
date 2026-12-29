import { execFile } from 'node:child_process'
import { link, lstat, unlink } from 'node:fs/promises'
import { join } from 'node:path'
import { promisify } from 'node:util'

const run = promisify(execFile)
// Node's rename always replaces. On a Mac volume without links, ask the kernel
// for RENAME_EXCL | RENAME_NOFOLLOW_ANY. Paths are arguments, never script text.
const exclusive = `
ObjC.bindFunction('renamex_np', ['int', ['char *', 'char *', 'unsigned int']])
function run(paths) { return $.renamex_np(paths[0], paths[1], 0x04 | 0x10) }
`

// Linkless volumes need an exclusive rename. Fail closed if the system
// cannot provide one. A separate existence check cannot protect a save.
async function move(source: string, destination: string) {
  if (process.platform === 'darwin') {
    const { stdout } = await run('/usr/bin/osascript', ['-l', 'JavaScript', '-e', exclusive, source, destination], { timeout: 10_000 })
    return stdout.trim() === '0'
  }
  if (process.platform === 'linux') {
    const script = `
import ctypes, os, sys
a, b = map(os.fsencode, sys.argv[1:])
print(ctypes.CDLL(None).renameat2(-100, a, -100, b, 1))
`
    const { stdout } = await run('/usr/bin/python3', ['-IS', '-c', script, source, destination], { timeout: 10_000 })
    return stdout.trim() === '0'
  }
  if (process.platform === 'win32') {
    const program = join(process.env.SystemRoot ?? 'C:\\Windows', 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe')
    const script = 'try { [IO.File]::Move($env:FROM_FILE, $env:TO_FILE)\n0 } catch { 1 }'
    const { stdout } = await run(program, ['-NoProfile', '-NonInteractive', '-Command', script], {
      windowsHide: true, timeout: 10_000, env: { ...process.env, FROM_FILE: source, TO_FILE: destination },
    })
    return stdout.trim() === '0'
  }
  return false
}

/** Publish a finished file only if the name is still free. */
export async function publishFile(source: string, destination: string) {
  try {
    await link(source, destination)
  } catch (error) {
    const code = (error as NodeJS.ErrnoException).code
    if (code !== 'ENOTSUP' && code !== 'EPERM') throw error
    if (await move(source, destination)) return
    if (await lstat(destination).catch(() => null)) throw Object.assign(new Error('File already exists.'), { code: 'EEXIST' })
    throw error
  }
  await unlink(source)
}

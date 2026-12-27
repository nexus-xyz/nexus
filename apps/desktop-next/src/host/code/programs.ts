import { spawn } from 'node:child_process'
import { constants } from 'node:fs'
import { access, stat } from 'node:fs/promises'
import { delimiter, isAbsolute, join } from 'node:path'

// Where the person's own programs are. An app that was not started from a terminal has the system's short PATH, so their
// login shell is asked once.

const WAIT_MS = 5_000
const MARK = '__nexus_path__'
let asked: Promise<string> | undefined

function shellPath(): Promise<string> {
  const shell = process.env.SHELL
  if (process.platform === 'win32' || !shell || !isAbsolute(shell)) return Promise.resolve('')
  return new Promise((resolve) => {
    // Like a new terminal window: the files that a person writes PATH in are read. Some shells print a greeting first.
    const child = spawn(shell, ['-ilc', `command printf '${MARK}%s${MARK}' "$PATH"`], { stdio: ['ignore', 'pipe', 'ignore'], timeout: WAIT_MS, detached: true, env: { ...process.env, DISABLE_AUTO_UPDATE: 'true' } })
    let said = ''
    child.stdout.on('data', (part: Buffer) => void (said = (said + part.toString()).slice(-100_000)))
    child.on('error', () => resolve(''))
    child.on('close', () => resolve(said.split(MARK)[1] ?? ''))
  })
}

/** The person's PATH: their shell's, then ours. */
export async function personPath(): Promise<string> {
  const found = await (asked ??= shellPath())
  const parts = [...found.split(delimiter), ...(process.env.PATH ?? '').split(delimiter)]
  // A folder named from where one stands would run what a project brings.
  return [...new Set(parts.filter((part) => part && isAbsolute(part)))].join(delimiter)
}

export async function programPath(name: string, path?: string): Promise<string | undefined> {
  const ends = process.platform === 'win32' ? ['.exe', '.cmd', '.bat'] : ['']
  for (const folder of (path ?? (await personPath())).split(delimiter))
    for (const end of ends) {
      const file = join(folder, name + end)
      const ok = await stat(file).then((found) => found.isFile() && access(file, constants.X_OK).then(() => true), () => false).catch(() => false)
      if (ok) return file
    }
  return undefined
}

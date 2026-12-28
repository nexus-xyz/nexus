import { spawn } from 'node:child_process'
import { existsSync } from 'node:fs'
import { homedir } from 'node:os'
import { delimiter, join } from 'node:path'

// "Open in editor": the first installed one opens the folder. The list and its order follow
// crates/nexus-workbench/src/editors.rs.

/** The command elsewhere, and the app on a Mac. */
const EDITORS: readonly (readonly [command: string, app: string])[] = [
  ['cursor', 'Cursor'],
  ['code', 'Visual Studio Code'],
  ['code-insiders', 'Visual Studio Code - Insiders'],
  ['codium', 'VSCodium'],
  ['windsurf', 'Windsurf'],
  ['zed', 'Zed'],
  ['zeditor', 'Zed'],
  ['idea', 'IntelliJ IDEA'],
  ['webstorm', 'WebStorm'],
  ['pycharm', 'PyCharm'],
  ['goland', 'GoLand'],
  ['rustrover', 'RustRover'],
  ['clion', 'CLion'],
  ['subl', 'Sublime Text'],
]

export interface Launch {
  command: string
  args: string[]
}

/** How an editor is told the line to open a file at. */
function at(editor: string, path: string, line: number): string[] {
  if (/^(cursor|code|code-insiders|codium|windsurf)$/.test(editor)) return ['--goto', `${path}:${line}`]
  if (/^(zed|zeditor|subl)$/.test(editor)) return [`${path}:${line}`]
  return ['--line', String(line), path]
}

export function editorFor(folder: string, os: NodeJS.Platform = process.platform, path = process.env.PATH ?? '', exists: (file: string) => boolean = existsSync, line?: number): Launch | undefined {
  if (os === 'darwin') {
    const app = EDITORS.map(([, app]) => app).find((app) => ['/Applications', join(homedir(), 'Applications')].some((dir) => exists(join(dir, `${app}.app`))))
    return app ? { command: 'open', args: ['-a', app, folder] } : undefined
  }
  const names = (command: string) => (os === 'win32' ? [`${command}.cmd`, `${command}.exe`] : [command])
  for (const [command] of EDITORS) {
    const found = path.split(delimiter).flatMap((dir) => (dir ? names(command).map((name) => join(dir, name)) : [])).find(exists)
    if (found) return { command: found, args: line ? at(command, folder, line) : [folder] }
  }
  return undefined
}

/** Between quotes, a Windows shell still reads these. The path can come from an agent's link. */
export const quotable = (path: string) => !/["%!^&|<>\r\n]/.test(path)

/** On another computer: Windows would send the person's sign-in there. A folder of WSL has such an address too, and is here. */
export const isAway = (path: string) => /^[\\/]{2}/.test(path) && !/^[\\/]{2}wsl(\$|\.localhost)[\\/]/i.test(path)

export function openInEditor(folder: string, line?: number): Promise<void> {
  const launch = editorFor(folder, process.platform, process.env.PATH ?? '', existsSync, line)
  if (!launch) throw new Error('No code editor found. Install one, such as VS Code, Cursor or Zed.')
  return new Promise((done, fail) => {
    // A .cmd file needs a shell on Windows; the folder is then quoted for it.
    const shell = launch.command.endsWith('.cmd')
    if (shell && !quotable(folder)) return fail(new Error("Open this file from your editor. Its path has special characters that Windows can't open safely."))
    const quote = (text: string) => (shell ? `"${text}"` : text)
    const child = spawn(quote(launch.command), launch.args.map(quote), { detached: true, stdio: 'ignore', shell })
    child.once('error', fail)
    child.once('spawn', () => {
      child.unref()
      done()
    })
  })
}

// A hand and an eye for an app that no test can talk to: today's app, on the screen of GitHub's computers. Places are
// counted from the right and the bottom of its window, as the app itself puts its notices there.
import { execFileSync } from 'node:child_process'
import { mkdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

const run = (program, ...words) => execFileSync(program, words, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], timeout: 60_000 }).trim()
const jxa = (text) => run('osascript', '-l', 'JavaScript', '-e', text)
const shell = (text) => run('pwsh', '-NoProfile', '-NonInteractive', '-Command', text)
const quoted = (text) => text.replaceAll("'", "''")

const mac = {
  // Its largest window. The system tells this to everyone.
  window: (pid) =>
    jxa(`ObjC.import('CoreGraphics'); ObjC.import('Foundation')
      const all = ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo(1, 0))) ?? []
      const mine = all.filter((one) => one.kCGWindowOwnerPID === ${pid} && one.kCGWindowLayer === 0).map((one) => one.kCGWindowBounds).sort((a, b) => b.Width * b.Height - a.Width * a.Height)[0]
      mine ? [mine.X, mine.Y, mine.Width, mine.Height].join(' ') : ''`),
  front: (pid) => jxa(`Application('System Events').processes.whose({ unixId: ${pid} })[0].frontmost = true`),
  click: (x, y) =>
    jxa(`ObjC.import('CoreGraphics'); const at = $.CGPointMake(${x}, ${y})
      for (const kind of [5, 1, 2]) { $.CGEventPost(0, $.CGEventCreateMouseEvent(null, kind, at, 0)); delay(0.1) }`),
  type: (text) => jxa(`Application('System Events').keystroke(${JSON.stringify(text)})`),
  settings: () => jxa(`Application('System Events').keystroke(',', { using: 'command down' })`),
  key: (name) => jxa(`Application('System Events').keyCode(${{ Return: 36, Tab: 48, Escape: 53 }[name]})`),
  picture: (path) => run('screencapture', '-x', path),
}
const NATIVE = `Add-Type -Namespace W -Name U -MemberDefinition '[DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr w, out R r); [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr w, ref P p); [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w); [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y); [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e); public struct R { public int L, T, Rt, B; } public struct P { public int X, Y; }'`
const windows = {
  window: (pid) => shell(`${NATIVE}; $w = (Get-Process -Id ${pid}).MainWindowHandle; if ($w -ne 0) { $r = New-Object W.U+R; $p = New-Object W.U+P; [void][W.U]::GetClientRect($w, [ref]$r); [void][W.U]::ClientToScreen($w, [ref]$p); "$($p.X) $($p.Y) $($r.Rt) $($r.B)" }`),
  front: (pid) => shell(`${NATIVE}; [void][W.U]::SetForegroundWindow((Get-Process -Id ${pid}).MainWindowHandle)`),
  click: (x, y) => shell(`${NATIVE}; [void][W.U]::SetCursorPos(${x}, ${y}); Start-Sleep -Milliseconds 150; [W.U]::mouse_event(2, 0, 0, 0, 0); Start-Sleep -Milliseconds 80; [W.U]::mouse_event(4, 0, 0, 0, 0)`),
  type: (text) => shell(`(New-Object -ComObject WScript.Shell).SendKeys('${quoted(text)}')`),
  settings: () => shell(`(New-Object -ComObject WScript.Shell).SendKeys('^,')`),
  key: (name) => shell(`(New-Object -ComObject WScript.Shell).SendKeys('{${{ Return: 'ENTER', Tab: 'TAB', Escape: 'ESC' }[name]}}')`),
  picture: (path) => shell(`Add-Type -AssemblyName System.Drawing, System.Windows.Forms; $s = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $b = New-Object System.Drawing.Bitmap $s.Width, $s.Height; [System.Drawing.Graphics]::FromImage($b).CopyFromScreen(0, 0, 0, 0, $b.Size); $b.Save('${quoted(path)}')`),
}
// No window manager: the app fills the made-up screen.
const linux = {
  window: () => `0 0 ${run('xdotool', 'getdisplaygeometry')}`,
  front: () => {},
  click: (x, y) => run('xdotool', 'mousemove', String(x), String(y), 'sleep', '0.1', 'click', '1'),
  type: (text) => run('xdotool', 'type', '--delay', '25', text),
  settings: () => run('xdotool', 'key', 'ctrl+comma'),
  key: (name) => run('xdotool', 'key', name),
  picture: (path) => run('import', '-window', 'root', path),
}
const hand = { darwin: mac, win32: windows, linux }[process.platform]

/** Where the window is: x, y, width and height. Undefined, as long as there is none. */
export const windowOf = (pid) => {
  const at = hand.window(pid).split(' ').map(Number)
  return at.length === 4 && at[2] > 300 ? at : undefined
}
/** Presses at a place that is so far from the right and the bottom. */
export function press(pid, right, bottom) {
  const [x, y, width, height] = windowOf(pid)
  hand.front(pid)
  hand.click(Math.round(x + width - right), Math.round(y + height - bottom))
}
/** Presses on the stable app's first page, whose message box is in the middle: so far from the box's right end, or in its
 *  middle, and so far below the middle of the window. */
export function pressBox(pid, fromEnd, below) {
  const [x, y, width, height] = windowOf(pid)
  const middle = (274 + width) / 2
  hand.front(pid)
  hand.click(Math.round(x + (fromEnd ? middle + Math.min(720, width - 322) / 2 - fromEnd : middle)), Math.round(y + height / 2 + below))
}
export function type(pid, text) {
  hand.front(pid)
  hand.type(text)
}
export function key(pid, name) {
  hand.front(pid)
  hand.key(name)
}
/** Opens its settings. */
export function settings(pid) {
  hand.front(pid)
  hand.settings()
}
export const pictures = join(process.cwd(), 'switched', 'pictures')
export function picture(name) {
  try {
    mkdirSync(pictures, { recursive: true })
    hand.picture(join(pictures, `${name}.png`))
  } catch (error) {
    console.log(`  no picture ${name}: ${error.message.split('\n')[0]}`)
  }
}

/** What the system calls the app, in each place where a person reads it. `shows` takes a picture of the About window. */
export async function namesSeen({ pid, program, version, shows }) {
  const lines = (text) => Object.fromEntries(text.split(/\r?\n/).filter(Boolean).map((line) => line.split('=')))
  if (process.platform === 'darwin') {
    // The words of the About window, without the app's icon and its version. It is a window with no title of its own.
    const names = lines(jxa(`const it = Application('System Events').processes.whose({ unixId: ${pid} })[0]; it.frontmost = true; delay(1)
      const menu = it.menuBars[0].menuBarItems[1]; const said = ['menu=' + menu.name(), 'dock=' + it.displayedName()]
      menu.click(); delay(0.5); menu.menus[0].menuItems[0].click(); delay(2)
      for (const one of it.windows()) { let texts = []; try { texts = one.staticTexts().map((text) => text.value()) } catch {}
        if (texts.some((text) => text.includes(${JSON.stringify(version)}))) said.push('about=' + texts[0]) }
      said.join('\\n')`))
    shows()
    if (!names.about) throw new Error(`The About window says nothing: ${JSON.stringify(names)}`)
    return names
  }
  if (process.platform === 'win32') {
    const names = lines(shell(`$k = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\NexusGPUI'; $f = (Get-Item '${quoted(program)}').VersionInfo
      "window=$((Get-Process -Id ${pid}).MainWindowTitle)"; "apps=$((Get-ItemProperty $k).DisplayName)"; "program=$($f.FileDescription)"; "product=$($f.ProductName)"
      Get-ChildItem "$env:APPDATA\\Microsoft\\Windows\\Start Menu\\Programs" -Recurse -Filter 'Nexus*.lnk' | ForEach-Object { "start=$($_.BaseName)" }
      Start-Process ms-settings:appsfeatures; Start-Sleep -Seconds 6`))
    shows()
    return names
  }
  const data = process.env.XDG_DATA_HOME ?? join(process.env.HOME, '.local', 'share')
  const id = run('xdotool', 'search', '--onlyvisible', '--class', 'nexus').split('\n').at(-1)
  return { window: run('xdotool', 'getwindowname', id), menu: /^Name=(.*)$/m.exec(readFileSync(join(data, 'applications', 'nexus-desktop-gpui.desktop'), 'utf8'))?.[1] }
}

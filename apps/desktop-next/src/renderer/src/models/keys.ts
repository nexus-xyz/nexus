import { platform } from '@/services/platform'

// Shortcuts as commands name them: `Mod+Shift+N`, `Mod+,`, `Escape`. Mod is Cmd on a Mac and Ctrl elsewhere.

/** One spelling for a shortcut: its modifiers in one order, then the key. `Ctrl` is the Control key on a Mac too. */
export function normalKeys(keys: string, mac = platform().os === 'mac'): string {
  // `Panel` is the key of the side pane's tools: Control on a Mac, Control with Alt elsewhere.
  // `Account` is the key that switches accounts: Control with Cmd on a Mac, Control with Alt elsewhere.
  // `Add` is the key that gives the message box a selection: Cmd on a Mac, Control with Shift elsewhere.
  const special: Record<string, string[]> = { Panel: mac ? ['Ctrl'] : ['Mod', 'Alt'], Account: mac ? ['Mod', 'Ctrl'] : ['Mod', 'Alt'], Add: mac ? ['Mod'] : ['Mod', 'Shift'] }
  // A `+` at the end is the key itself.
  const parts = keys.split(/\+(?=.)/).flatMap((part) => special[part.trim()] ?? [part.trim()])
  // Elsewhere Control is what Mod stands for.
  if (!mac) for (let i = 0; i < parts.length - 1; i++) if (parts[i]!.toLowerCase() === 'ctrl') parts[i] = 'Mod'
  const key = parts.pop() || '+'
  const modifiers = ['Mod', 'Ctrl', 'Alt', 'Shift'].filter((one) => parts.some((part) => part.toLowerCase() === one.toLowerCase()))
  return [...modifiers, key.length === 1 ? key.toUpperCase() : key].join('+')
}

/** Signs that Alt or Shift turn into another character. */
const SIGNS: Record<string, string> = { BracketLeft: '[', BracketRight: ']', Slash: '/', Backslash: '\\' }

/** The shortcut a key press is. */
export function keysOf(event: Pick<KeyboardEvent, 'key' | 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>, mac = platform().os === 'mac'): string {
  // Shift and Alt change the character, so a letter or a digit goes by its place on the keyboard.
  const place = /^(?:Key([A-Z])|Digit(\d))$/.exec(event.code)
  const sign = SIGNS[event.code]
  const bySign = sign && (event.altKey || (event.shiftKey && (sign === '[' || sign === ']')))
  // Ctrl+Shift+` is Ctrl+~, whichever of the two characters the keyboard says.
  const tilde = event.shiftKey && event.code === 'Backquote'
  const key = place && (event.altKey || event.shiftKey) ? (place[1] ?? place[2]!) : bySign ? sign : tilde ? '~' : event.key
  const modifiers = [
    (mac ? event.metaKey : event.ctrlKey) && 'Mod',
    mac && event.ctrlKey && 'Ctrl',
    event.altKey && 'Alt',
    event.shiftKey && 'Shift',
  ].filter(Boolean)
  return [...modifiers, key.length === 1 ? key.toUpperCase() : key].join('+')
}

const MAC: Record<string, string> = { Mod: '⌘', Ctrl: '⌃', Alt: '⌥', Shift: '⇧', Enter: '↵', Escape: 'esc' }
const OTHER: Record<string, string> = { Mod: 'Ctrl', Enter: '↵', Escape: 'Esc' }

/** A shortcut as the person reads it: "⌘N", "Ctrl N". */
export const keysLabel = (keys: string) => keyCaps(keys).join(platform().os === 'mac' ? '' : ' ')

/** Its keys one by one, each as the person reads it. */
export const keyCaps = (keys: string): string[] =>
  normalKeys(keys)
    .split(/\+(?=.)/)
    .map((part) => (platform().os === 'mac' ? MAC : OTHER)[part] ?? part)

/** A global shortcut as the system names it (`CommandOrControl+Shift+J`), in the app's own names. */
export const keysOfGlobal = (shortcut: string) => shortcut.replace(/CommandOrControl/, 'Mod').replace(/\bControl\b/, 'Ctrl')

/** Whether two shortcuts are one press. A key press says ` ` and `ArrowUp` where the system says `Space` and `Up`. */
export function sameKeys(a: string, b: string): boolean {
  const one = (keys: string) => normalKeys(keys).replace(/\+ $/, '+Space').replace(/\+(Up|Down|Left|Right)$/, '+Arrow$1')
  return one(a) === one(b)
}

/** The keys a shortcut can start with, as this computer names them. */
export const modifierNames = () => (platform().os === 'mac' ? '⌘, ⌥ or ⌃' : 'Ctrl or Alt')

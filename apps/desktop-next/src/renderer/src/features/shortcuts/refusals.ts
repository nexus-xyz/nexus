import { normalKeys } from '@/models/keys'

/** Why a combination cannot be given to a command (crates/nexus-desktop-core/src/key_bindings.rs). */
export function refusal(keys: string): string | undefined {
  const one = normalKeys(keys)
  const is = (...list: string[]) => list.some((other) => normalKeys(other) === one)
  if (is('Mod+Q', 'Mod+W', 'Mod+H', 'Mod+M', 'Mod+`', 'Mod+ ', 'Mod+Tab', 'Mod+Shift+3', 'Mod+Shift+4', 'Mod+Shift+5')) return 'Your system uses this shortcut.'
  if (is('Mod+A', 'Mod+C', 'Mod+X', 'Mod+V', 'Mod+Z', 'Mod+Y', 'Mod+Shift+Z')) return 'Text boxes use this shortcut.'
  if (is('Mod+K')) return 'This shortcut opens the command palette.'
  if (is('Mod+Shift+N')) return 'This shortcut opens a new window.'
  if (is('Mod+,')) return 'This shortcut opens Settings.'
  if (is('Mod+B', 'Mod+\\')) return 'This shortcut hides or shows the sidebar.'
  if (is('Mod+=', 'Mod++', 'Mod+-', 'Mod+0')) return 'This shortcut changes the text size.'
  return undefined
}

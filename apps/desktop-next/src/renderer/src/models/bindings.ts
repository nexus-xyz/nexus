import { debouncedWriter, onOtherWindow, readJson } from '@/services/persist'
import { platform } from '@/services/platform'
import { type Command, commands } from './registry'
import { deviceStore } from './scope'

// The shortcuts a person changed on this device (Settings > Keyboard shortcuts). Only the changes are kept: a command
// id to its new keys, or to '' for none. They are put on the commands themselves, so menus and tooltips show them too.

/** These keep their keys. */
export const FIXED = new Set(['settings.open', 'palette.open', 'sidebar.toggle', 'window.new', 'app.quit', ...Array.from({ length: 9 }, (_, i) => `session.jump${i + 1}`)])

const read = () => readJson<Record<string, string>>('shortcuts', {}, (v): v is Record<string, string> => typeof v === 'object' && v !== null)
export const useBindings = deviceStore<Record<string, string>>(read)
useBindings.subscribe(debouncedWriter('shortcuts'))
// Changed in another window: the keys work here too.
onOtherWindow((key) => {
  if (key !== 'shortcuts') return
  useBindings.setState(read(), true)
  applyBindings()
})

/** Keys that a browser keeps for itself, and what the command has there instead. */
const IN_BROWSER: Record<string, string> = { 'session.new': 'Alt+N' }

const usual = new WeakMap<Command, string | undefined>()

/** The keys the app came with. */
export const defaultKeys = (command: Command) => (usual.has(command) ? usual.get(command) : command.keys)

export function applyBindings() {
  const changed = useBindings.getState()
  for (const command of commands.every()) {
    if (!usual.has(command)) usual.set(command, (platform().kind === 'browser' && IN_BROWSER[command.id]) || command.keys)
    command.keys = (!FIXED.has(command.id) && command.id in changed ? changed[command.id] : usual.get(command)) || undefined
  }
}

/** `undefined` puts the usual keys back. */
export function bind(id: string, keys: string | undefined) {
  const next = { ...useBindings.getState() }
  if (keys === undefined) delete next[id]
  else next[id] = keys
  useBindings.setState(next, true)
  applyBindings()
}
export function resetBindings() {
  useBindings.setState({}, true)
  applyBindings()
}

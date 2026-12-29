import { keysOfGlobal, sameKeys } from '@/models/keys'
import { commands } from '@/models/registry'

/** The name of the app's command that has these keys. A second key is named after its command. */
export function takenBy(keys: string, except?: string): string | undefined {
  const taken = commands.every().find((one) => one.id !== except && one.keys && sameKeys(one.keys, keys))
  return taken && (taken.id.endsWith('.alias') ? (commands.get(taken.id.slice(0, -'.alias'.length))?.label ?? taken.label) : taken.label)
}

/** Whether the shortcut that works in every app has these keys: it would take them from a command. */
export const isGlobal = (keys: string, shortcut: string | null | undefined) => !!shortcut && sameKeys(keysOfGlobal(shortcut), keys)

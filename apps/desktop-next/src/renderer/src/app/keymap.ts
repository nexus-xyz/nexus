import { useEffect } from 'react'
import { applyBindings, useBindings } from '@/models/bindings'
import { normalKeys, keysOf } from '@/models/keys'
import { type Route, routes, useNavigation, warmRoute } from '@/models/navigation'
import { type Command, commands } from '@/models/registry'
import { on } from '@/services/platform'
import { alsoForOthers } from '@/ui/HoverCard'
import { escapeField, keepCursor, ringForKeys, pageOpens, typeHome } from './typing'

// Every shortcut is a command's (`defineCommand` in a feature's register.ts). Menus, dialogs and fields come first:
// a key they used never gets here.
// Escape belongs to the innermost control first (for example the scope menu, then Find).
// Otherwise it leaves a field without discarding text. Only an unclaimed Escape, including
// one in an empty message box, can stop the current run.

const byKeys = new Map<string, Command>()
let known: readonly Command[] = []
let bound: object = {}

function commandFor(keys: string): Command | undefined {
  // What a layout hides keeps its shortcut.
  if (known !== commands.every() || bound !== useBindings.getState()) {
    known = commands.every()
    bound = useBindings.getState()
    applyBindings()
    byKeys.clear()
    for (const command of known) if (command.keys) byKeys.set(normalKeys(command.keys), command)
  }
  return byKeys.get(keys)
}

const typing = (target: EventTarget | null) => target instanceof HTMLElement && (target.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName))

/** A session that its server has named has another address now, and is the page that it was: letters for its box wait on. */
const viewOf = ({ name, params }: Route) => routes.get(name)?.view?.(params as Record<string, string>)
const sameView = (one: Route, other: Route) => one === other || (one.name === other.name && viewOf(one) !== undefined && viewOf(one) === viewOf(other))

export function useKeymap() {
  useEffect(() => {
    applyBindings()
    const keep = keepCursor()
    const rings = ringForKeys()
    const press = (event: KeyboardEvent) => {
      if ((event.defaultPrevented && !alsoForOthers.has(event)) || event.isComposing) return
      // Settings opens with Mod and a comma: its code is on its way before the comma.
      if (event.key === 'Control' || event.key === 'Meta') warmRoute('settings')
      const keys = keysOf(event)
      // A plain letter in a field is text.
      if (typing(event.target) && !/^(Mod|Ctrl|Alt)\+|^(Shift\+)?F\d+$/.test(keys) && keys !== 'Escape') return
      if (keys === 'Escape' && escapeField(event)) return event.preventDefault()
      const command = commandFor(keys)
      if (!command || command.when?.() === false || command.keyWhen?.(event) === false) return typeHome(event)
      event.preventDefault()
      command.run()
    }
    window.addEventListener('keydown', press)
    const opens = useNavigation.subscribe(({ route }, was) => !sameView(route, was.route) && pageOpens())
    const stop = on('app.menu', (id) => {
      const command = commands.get(id)
      if (command && command.when?.() !== false) command.run()
    })
    return () => {
      window.removeEventListener('keydown', press)
      keep()
      rings()
      opens()
      stop()
    }
  }, [])
}

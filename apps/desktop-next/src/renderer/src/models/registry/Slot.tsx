import { type ComponentType, Suspense } from 'react'
import { type Slots, slotEntries } from './index'

/** Draws what features put in a place of this view: `<Slot name="session.header" session={id} />`. */
export function Slot<Name extends keyof Slots>({ name, ...props }: { name: Name } & Slots[Name]) {
  return slotEntries.use().map(({ id, slot, component }) => {
    if ((slot as keyof Slots) !== name) return null
    const Part = component as ComponentType<object>
    // A part that loads on first use waits in its own place. Without this the whole view around it is hidden while it
    // loads: the message box loses its focus, and what is typed or pressed then goes nowhere.
    return (
      <Suspense key={id}>
        <Part {...props} />
      </Suspense>
    )
  })
}

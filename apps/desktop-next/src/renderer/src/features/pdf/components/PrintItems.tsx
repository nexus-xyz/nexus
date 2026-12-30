import { useStore } from 'zustand'
import { MenuItem, MenuSeparator } from '@/ui'
import type { Notebook } from '../notebook'

interface Props {
  store: Notebook['store']
  focus(): void
  busy: boolean
  run(notes: boolean): void
}

export function PrintItems({ store, focus, busy, run }: Props) {
  const marked = useStore(store, ({ notes, places, lost }) => notes.some(({ id, kind, card }) =>
    kind.kind === 'ink' || !!places.get(id)?.length || (!!card && kind.kind !== 'desk' && !lost.has(id))))
  const print = (notes: boolean) => {
    focus()
    run(notes)
  }
  return (
    <>
      <MenuSeparator />
      <MenuItem disabled={busy} movesFocus onSelect={() => print(false)}>Print PDF…</MenuItem>
      {marked && <MenuItem disabled={busy} movesFocus onSelect={() => print(true)}>Print with notes…</MenuItem>}
    </>
  )
}

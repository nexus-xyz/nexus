import { type ReactElement, useSyncExternalStore } from 'react'
import { Copy, Ellipsis, FolderInput } from 'lucide-react'
import { keyCaps } from '@/models/keys'
import { useReadOnly } from '@/models/sessions'
import { menuEntries, type MenuEntry, menuFactsNow, type Menus, watchMenuFacts } from '@/models/registry'
import { ContextMenu, ContextMenuCheckItem, ContextMenuItem, ContextMenuSeparator, ContextMenuSub, MenuCheckItem, MenuItem, MenuSeparator, MenuSub } from '@/ui'

type Name = keyof Menus

/** What a long menu keeps in a menu of its own. */
export const MOVE = { label: 'Move', icon: FolderInput }
export const COPY = { label: 'Copy', icon: Copy }
export const MORE = { label: 'More', icon: Ellipsis }

/** The items of a menu that features registered with `defineMenuItem`, with a line between groups. */
function useEntries<N extends Name>(menu: N, about: Menus[N]): MenuEntry<N>[][] {
  const reads = useReadOnly('session' in about ? String(about.session) : '')
  useSyncExternalStore(watchMenuFacts, menuFactsNow)
  const mine = (menuEntries.use() as unknown as MenuEntry<N>[]).filter((entry) => entry.menu === menu && (!reads || (typeof entry.reads === 'function' ? entry.reads(about) : entry.reads)) && entry.when?.(about) !== false)
  const groups = new Map<number, MenuEntry<N>[]>()
  for (const entry of mine) groups.set(entry.group ?? 0, [...(groups.get(entry.group ?? 0) ?? []), entry])
  return [...groups].sort(([a], [b]) => a - b).map(([, entries]) => entries)
}

function Items<N extends Name>({ menu, about, context }: { menu: N; about: Menus[N]; context?: boolean }) {
  const Item = context ? ContextMenuItem : MenuItem
  const Choice = context ? ContextMenuCheckItem : MenuCheckItem
  const Line = context ? ContextMenuSeparator : MenuSeparator
  const Sub = context ? ContextMenuSub : MenuSub
  const row = ({ id, label, icon, keys, destructive, movesFocus, checked, run }: MenuEntry<N>) => {
    const text = typeof label === 'function' ? label(about) : label
    if (checked)
      return (
        <Choice key={id} checked={checked(about)} onSelect={() => run(about)}>
          {text}
        </Choice>
      )
    return (
      <Item key={id} icon={icon} keys={keys ? keyCaps(keys) : undefined} destructive={destructive} movesFocus={movesFocus} onSelect={() => run(about)}>
        {text}
      </Item>
    )
  }
  return useEntries(menu, about).flatMap((entries, at) => [
    at > 0 && <Line key={`line-${at}`} />,
    ...entries.map((entry) => {
      const { under } = entry
      if (!under) return row(entry)
      const all = entries.filter((one) => one.under === under)
      // One alone needs no row to hold it.
      if (all.length === 1) return row(entry)
      return (
        all[0] === entry && (
          <Sub key={under.label} label={under.label} icon={under.icon}>
            {all.map(row)}
          </Sub>
        )
      )
    }),
  ])
}

/** Inside a `<MenuContent>`: `<EntryItems menu="session" about={{ session }} />`. */
export const EntryItems = <N extends Name>(props: { menu: N; about: Menus[N] }) => <Items {...props} />

/** The same menu on a right click of `children`. */
export const EntryContextMenu = <N extends Name>({ children, ...props }: { menu: N; about: Menus[N]; children: ReactElement }) => (
  <ContextMenu content={<Items {...props} context />}>{children}</ContextMenu>
)

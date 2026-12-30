import { Fragment, type KeyboardEvent, useEffect, useId, useLayoutEffect, useRef, useState } from 'react'
import { Icon, PickerLabel, PickerList, PickerRow, SearchRow as SearchField } from '@/ui'
import { matching } from './search'

import type { Props, SearchRow } from './SearchMenu'

/** Room for a list that is not here yet, in px. */
const LONG = 420

export function Panel({ label, empty, none, rows: all, note, waits, onClose }: Props & { onClose(): void }) {
  const id = useId()
  const list = useRef<HTMLDivElement>(null)
  // As tall as it opens, it stays: a box that changes its size with each letter, or as the rest of a list comes, jumps, and
  // can even go to the other side of its button.
  const [tall] = useState(waits ? LONG : undefined)
  useLayoutEffect(() => {
    const { style, offsetHeight } = list.current!
    style.flex = `0 1 ${Math.max(tall ?? 0, offsetHeight)}px`
  }, [tall])
  const [search, setSearch] = useState('')
  const [at, setAt] = useState<number>()
  const found = matching(all.filter((row) => !row.always && !(search ? row.more : row.hidden)), search, ({ name }) => name)
  const rows = [...found, ...all.filter(({ always }) => always)]
  const active = Math.min(at ?? (search ? 0 : Math.max(found.findIndex(({ checked }) => checked), 0)), rows.length - 1)
  useEffect(() => void list.current?.querySelector('[data-active]')?.scrollIntoView({ block: 'nearest' }), [active])

  const pick = (row: SearchRow | undefined) => {
    if (!row) return
    if (!row.more) onClose()
    row.run()
  }
  const press = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing) return
    if (event.key === 'ArrowDown') setAt(rows.length ? (active + 1) % rows.length : 0)
    else if (event.key === 'ArrowUp') setAt(rows.length ? (active + rows.length - 1) % rows.length : 0)
    else if (event.key === 'Enter') pick(rows[active])
    else if (event.key === 'Escape' && search) setSearch('')
    else return
    event.preventDefault()
    event.stopPropagation()
  }
  const show = (row: SearchRow, index: number) => (
    <PickerRow
      key={row.key}
      id={`${id}-${index}`}
      mark={row.mark ?? (row.icon && <Icon icon={row.icon} />)}
      label={row.name}
      title={row.name}
      trailing={row.hint}
      checked={row.checked === true}
      active={index === active}
      onPointerMove={() => index !== active && setAt(index)}
      onClick={() => pick(row)}
    />
  )
  const foot = rows.slice(found.length)
  return (
    <div ref={list} className="flex min-h-0 flex-1 flex-col">
      <SearchField role="combobox" aria-expanded aria-controls={id} aria-activedescendant={rows[active] ? `${id}-${active}` : undefined} aria-label={label} placeholder={label} value={search} onKeyDown={press} onChange={(event) => (setSearch(event.target.value), setAt(undefined))} />
      <PickerList id={id} aria-label={label} className="flex-1">
        {found.length === 0 && <p className="px-2 py-1.5 text-sm break-words text-muted-foreground">{search ? none(search) : empty}</p>}
        {found.map((row, index) => (
          <Fragment key={row.key}>
            {!search && row.group && row.group !== found[index - 1]?.group && <PickerLabel className="first-of-type:pt-2">{row.group}</PickerLabel>}
            {show(row, index)}
          </Fragment>
        ))}
        {note && <div className="flex items-center gap-2 px-2 py-1.5 text-sm text-muted-foreground">{note}</div>}
      </PickerList>
      {/* What makes a new one stays in view, however long the list is. */}
      {foot.length > 0 && (
        <PickerList aria-label="More" className="shrink-0 border-t border-border">
          {foot.map((row, index) => show(row, found.length + index))}
        </PickerList>
      )}
    </div>
  )
}
